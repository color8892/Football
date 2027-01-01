#include "Body/LiveAction.h"

#include "Body/Limbs.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "Sim/SimState.h"

using namespace FootBallLimbs;

namespace
{
	/** The recorded people are a little taller than the simulator's. */
	constexpr double Fit = 0.94;
	/** From the recorded ankle joint down to the ankle of a live pose. */
	constexpr double AnkleDrop = 0.03;
	/** How far the recorded foot points down when it stands flat, from ankle to toe joint. */
	constexpr double FootPitch = 0.62;

	/**
	 * The key moments are those of client/godot/moves.gd. "soccer tackle" and "soccer tackle (3)"
	 * are missing on purpose: they show the player who is brought down, not the one who tackles.
	 */
	const FActionClip Table[] = {
		{TEXT("kick soccerball"), 0.05, 0.28, 0.57, 0},
		{TEXT("kick soccerball (2)"), 0.03, 0.25, 0.50, 1},
		{TEXT("strike foward jog"), 0.27, 0.47, 1.15, 1},
		{TEXT("soccer penalty kick"), 0.45, 0.75, 1.35, 1},
		{TEXT("goalkeeper drop kick"), 1.92, 2.15, 2.80, 1},
		{TEXT("header soccerball"), 0.45, 0.91, 1.50, INDEX_NONE},
		{TEXT("header soccerball (2)"), 0.80, 1.25, 1.80, INDEX_NONE},
		{TEXT("throw in"), 0.95, 1.58, 2.30, INDEX_NONE},
		{TEXT("receive soccerball"), 0.55, 1.13, 1.75, 0},
		{TEXT("kneeing soccerball"), 0.10, 0.50, 0.85, 0},
		{TEXT("kneeing soccerball (2)"), 0.02, 0.29, 0.60, 1},
		{TEXT("soccer tackle (2)"), 0.02, 0.22, 1.75, 1},
		// From Epic's sample, see tools/export_sample_motion.py. The simulator knows no slide, so this
		// is for whoever wins the ball at a run.
		{TEXT("slide tackle"), 0.00, 0.23, 1.28, 0},
		{TEXT("goalkeeper diving save"), 0.45, 1.05, 3.30, INDEX_NONE},
		{TEXT("goalkeeper diving save (2)"), 0.40, 0.95, 3.15, INDEX_NONE},
		{TEXT("goalkeeper diving save (quick)"), 0.45, 1.05, 2.75, INDEX_NONE},
		{TEXT("goalkeeper diving save (2) (quick)"), 0.40, 0.95, 2.52, INDEX_NONE},
		{TEXT("goalkeeper body block"), 0.35, 0.87, 2.55, INDEX_NONE},
		{TEXT("goalkeeper scoop"), 0.25, 0.86, 1.75, INDEX_NONE},
		{TEXT("goalkeeper catch"), 0.35, 0.90, 1.80, INDEX_NONE},
		{TEXT("goalkeeper catch (2)"), 0.05, 0.38, 1.10, INDEX_NONE},
		{TEXT("goalkeeper catch (4)"), 0.45, 0.84, 1.45, INDEX_NONE},
		{TEXT("goalkeeper overhand throw"), 1.25, 1.55, 2.35, INDEX_NONE},
	};

	const TCHAR* const SlideName = TEXT("slide tackle");
	/** From here on the slider is up enough to run on. */
	constexpr double SlideUp = 0.90;
	/** Metres a second from which somebody slides for the ball, seen coming and when it is met. */
	constexpr double SlidePace = 5.;
	constexpr double SlideLeast = 4.;

	bool IsSoft(const FString& Act)
	{
		return Act == TEXT("pass") || Act == TEXT("through") || Act == TEXT("cutback") || Act == TEXT("one_two") || Act == TEXT("knock");
	}
	bool IsHard(const FString& Act) { return Act == TEXT("long") || Act == TEXT("cross") || Act == TEXT("shot"); }
	/** Restarts that are kicked. */
	bool IsPlaced(const FString& Act)
	{
		return Act == TEXT("corner") || Act == TEXT("goal_kick") || Act == TEXT("free_kick") || Act == TEXT("penalty")
			|| Act == TEXT("offside") || Act == TEXT("indirect") || Act == TEXT("kickoff") || Act == TEXT("halftime") || Act == TEXT("goal");
	}

	FVector FaceOf(const FSimPlayer& Player)
	{
		return FVector(Player.Face.X, 0., Player.Face.Z).GetSafeNormal(UE_SMALL_NUMBER, FVector(0., 0., -1.));
	}

	double NearFoot(const FSimPlayer& Player, const FVector& Ball, int32& Side)
	{
		const double Left = FVector::Dist(Player.Points[3], Ball);
		const double Right = FVector::Dist(Player.Points[4], Ball);
		Side = Left < Right ? 0 : 1;
		return FMath::Min(Left, Right);
	}

	void Close(double& Value, double Goal, double Rise, double Fall)
	{
		Value += FMath::Clamp(Goal - Value, -Fall, Rise);
	}

	/** Part of the way from A to B. Goes on round the same side as in the last state when the two are nearly opposite. */
	FAxes Between(const FAxes& A, const FAxes& B, double U, FQuat& Last)
	{
		if (U <= 0.)
		{
			Last = FQuat::Identity;
			return A;
		}
		const FQuat From = A.ToQuat();
		FQuat Turn = From.Inverse() * B.ToQuat();
		Turn = (Turn | Last) < 0. ? Turn * -1. : Turn;
		Last = Turn;
		return FAxes::From((From * FQuat::SlerpFullPath(FQuat::Identity, Turn, U)).GetNormalized());
	}

	/** An elbow or a knee turns round its limb at no more than 15 degrees a state, never through it. */
	FVector Swing(FVector& Last, const FVector& Goal, const FVector& Way)
	{
		const FVector Axis = Way.GetSafeNormal(1e-6, Up);
		const FVector To = Slide(Goal, Axis).GetSafeNormal(1e-4);
		const FVector From = Slide(Last, Axis).GetSafeNormal(1e-4);
		if (From.IsZero() || To.IsZero())
		{
			Last = To.IsZero() ? From : To;
			return Last;
		}
		const double Angle = FMath::Atan2(Dot(Cross(From, To), Axis), Dot(From, To));
		Last = FAxes::Around(Axis, FMath::Clamp(Angle, -0.26, 0.26)).Turn(From);
		return Last;
	}

	/** Y exactly along Way, X as close to Side as that allows. */
	FAxes Beside(const FVector& Way, const FVector& Side)
	{
		const FVector Y = Way.GetSafeNormal(UE_SMALL_NUMBER, Up);
		FVector Z = Cross(Side, Y);
		Z = Z.GetSafeNormal(1e-6, Cross(FVector(1., 0., 0.), Y).GetSafeNormal(1e-6, FVector(0., 0., 1.)));
		return {Cross(Y, Z), Y, Z};
	}
}

TConstArrayView<FActionClip> FLiveActions::Clips() { return Table; }

FLiveActions::FLiveActions()
	: Bank(FParse::Param(FCommandLine::Get(), TEXT("NoLiveActions")) ? nullptr : FMotionBank::Default())
{
}

bool FLiveActions::FMove::IsSlide() const { return Kind == EKind::Tackle && Clip && Clip->Name == SlideName; }

bool FLiveActions::FMove::IsShown() const
{
	if (!Clip)
	{
		return false;
	}
	for (const double W : Weight)
	{
		if (W > 0.)
		{
			return true;
		}
	}
	return false;
}

/** The clip at the cursor, and what is left of the last break on top. */
void FLiveActions::Sample(FMove& Move) const
{
	const TArray<TArray<FVector3f>>& Poses = Move.Clip->Poses;
	const double At = FMath::Clamp(Move.Cursor * Move.Clip->Rate, 0., double(Poses.Num() - 1));
	const int32 K = FMath::Min(FMath::FloorToInt32(At), Poses.Num() - 2);
	// Hips, chest, neck, head and its top have no side.
	static constexpr int32 Other[Joints] = {0, 1, 2, 3, 4, 8, 9, 10, 5, 6, 7, 15, 16, 17, 18, 11, 12, 13, 14};
	for (int32 J = 0; J < Joints; ++J)
	{
		const int32 From = Move.bMirror ? Other[J] : J;
		FVector3f V = FMath::Lerp(Poses[K][From], Poses[K + 1][From], float(At - K));
		V.X = Move.bMirror ? -V.X : V.X;
		Move.Pose[J] = V + Move.Rest[J];
	}
}

/** Goes on elsewhere in the clip, or in another one, from the pose that is showing. */
void FLiveActions::Jump(FMove& Move, double To)
{
	const bool bShown = Move.IsShown();
	FVector3f Before[Joints];
	FMemory::Memcpy(Before, Move.Pose, sizeof(Before));
	Move.Cursor = To;
	Move.Healing = 0.;
	for (FVector3f& V : Move.Rest)
	{
		V = FVector3f::ZeroVector;
	}
	Sample(Move);
	if (bShown)
	{
		for (int32 J = 0; J < Joints; ++J)
		{
			Move.Rest[J] = Before[J] - Move.Pose[J];
			Move.Pose[J] = Before[J];
		}
	}
}

void FLiveActions::Start(FMove& Move, EKind Kind, const TCHAR* Name, bool bMirror, double From)
{
	const FActionClip* Action = nullptr;
	for (const FActionClip& Entry : Table)
	{
		Action = FCString::Strcmp(Entry.Name, Name) == 0 ? &Entry : Action;
	}
	const FMotionClip* Clip = Bank->Actions.Find(Name);
	if (!Action || !Clip)
	{
		return;
	}
	const bool bShown = Move.IsShown();
	Move.Kind = Kind;
	Move.Action = Action;
	Move.Clip = Clip;
	Move.bMirror = bMirror;
	Move.Leg = Action->Leg < 0 ? INDEX_NONE : bMirror ? 1 - Action->Leg : Action->Leg;
	Move.Due.Reset();
	Move.Since = INDEX_NONE;
	Move.bMet = Move.bLeaving = Move.bSlide = Move.bSoft = false;
	Move.SpotGrip = 0.;
	if (!bShown)
	{
		for (double& W : Move.Weight)
		{
			W = 0.;
		}
		Move.Pull = FVector::ZeroVector;
		Move.Carry = 0.;
		for (FVector& V : Move.Poles)
		{
			V = FVector::ZeroVector;
		}
	}
	Jump(Move, From);
}

/** The ball is met now: the key moment, Late seconds ago. */
void FLiveActions::Meet(FMove& Move, int32 Part, double Late)
{
	Move.bMet = true;
	// The decision is gone from the state that carries it out.
	Move.bLeaving = false;
	Move.Due.Reset();
	Jump(Move, Move.Action->Key + Late);
	if (Part >= 0)
	{
		Move.Grip[Part] = 1.;
	}
}

void FLiveActions::Advance(FMove& Move, const FSimState& State, int32 Index, double Seconds)
{
	for (int32 Part = 0; Part < 7; ++Part)
	{
		Move.Grip[Part] = FMath::Max(0., Move.Grip[Part] - (Part < 5 ? 6. : 5.) * Seconds);
	}
	Move.SpotGrip = FMath::Max(0., Move.SpotGrip - 9. * Seconds);
	if (!Move.Clip)
	{
		return;
	}
	const FSimPlayer& Player = State.Players[Index];
	const FActionClip& Action = *Move.Action;
	if (Move.bMet)
	{
		Move.Cursor += Seconds;
	}
	else if (Move.Due)
	{
		const double Left = (*Move.Due - State.Tick) / 120.;
		// Nobody touched it at the time. Play on: the kick or the save missed.
		Move.bMet = Left < -0.05;
		Move.Cursor = FMath::Clamp(Action.Key - Left, Move.Cursor, Move.Cursor + 2. * Seconds);
	}
	else
	{
		// The foot has yet to get there. Wait at the end of the back-swing.
		Move.Cursor = FMath::Min(Move.Cursor + Seconds, FMath::Max(Move.Cursor, Action.Key - 0.07));
	}
	if (Move.Kind == EKind::Kick && !Move.bMet && !Move.Due && Move.Leg >= 0)
	{
		// Nobody knows yet when the foot gets there. Keep it near enough to be in time.
		double& Grip = Move.Grip[3 + Move.Leg];
		Grip = FMath::Max(Grip, Move.Clip->Name.StartsWith(TEXT("kick")) ? 0.6 : 0.4);
	}
	if (Move.Kind == EKind::Kick && !Move.bMet && Move.Due && State.Owner == INDEX_NONE)
	{
		Move.Spot = State.Ball - FaceOf(Player) * 0.16 - FVector(0., 0.04, 0.);
		Move.SpotGrip = FMath::Clamp(1. - (*Move.Due - State.Tick) / 120. / 0.15, 0., 1.);
	}
	if (Move.IsSlide() && !Move.bMet && Move.Due)
	{
		// The leading foot goes to the ball itself: the simulator's own foot is still under its hips.
		Move.Spot = State.Ball - FaceOf(Player) * 0.14 - FVector(0., 0.04, 0.);
		Move.SpotGrip = FMath::Max(Move.SpotGrip, FMath::Min(FMath::Clamp(1. - (*Move.Due - State.Tick) / 120. / 0.12, 0., 1.), Move.SpotGrip + 18. * Seconds));
	}
	// Both hands on the ball from the grass until it leaves them.
	const bool bHolds = Move.Kind == EKind::Throw && Move.Due && !Move.bMet && *Move.Due - State.Tick <= 156;
	Close(Move.Carry, bHolds ? 1. : 0., 5. * Seconds, 9. * Seconds);
	if (bHolds)
	{
		Move.Ball = State.Ball;
	}
	if (Move.Kind == EKind::Dive && Move.bMet)
	{
		// Long enough on the ground for a recording, too long for a match. The quick ones are made for it.
		const bool bLow = Move.Clip->Name == TEXT("goalkeeper diving save");
		const double Down = bLow ? 1.45 : Move.Clip->Name == TEXT("goalkeeper diving save (2)") ? 1.47 : 1.10;
		const double Rises = bLow ? 2.08 : Down > 1.4 ? 2.11 : 1.50;
		if (!Move.Clip->Name.EndsWith(TEXT("(quick)")) && Move.Cursor >= Down && Move.Cursor < Rises)
		{
			Jump(Move, Rises);
		}
	}
	if (Move.Kind == EKind::Dive || Move.Kind == EKind::Save || Move.Kind == EKind::Leap)
	{
		// The gloves go to the ball, and stay with it while it is near.
		const double Left = Move.Due && !Move.bMet ? FMath::Max(0., (*Move.Due - State.Tick) / 120.) : 1.;
		for (int32 Part = 5; Part < 7; ++Part)
		{
			const double Away = FVector::Dist(Player.Points[Part], State.Ball);
			const double Goal = FMath::Max(1. - Left / 0.25, 1. - (Away - 0.3) / 0.7);
			double& Grip = Move.Grip[Part];
			Grip = FMath::Max(Grip, FMath::Min(FMath::Clamp(Goal, 0., 1.), Grip + 9. * Seconds));
		}
	}
	if (Move.Kind == EKind::Trap && Move.Leg >= 0 && (Move.bMet ? Move.Cursor - Action.Key < 0.05 : Move.Due && *Move.Due - State.Tick < 20))
	{
		// The foot goes to the ball over a few states. It decays above.
		double& Grip = Move.Grip[3 + Move.Leg];
		Grip = FMath::Min(1., Grip + 14. * Seconds);
	}
	const double After = Move.Cursor - Action.Key;
	const bool bOwner = State.Owner == Index;
	switch (Move.Kind)
	{
	case EKind::Tackle:
		// Down only when the ball gets away at pace. Whoever wins it stays up and plays on.
		if (!Move.bLeaving && !Move.bSlide && Move.bMet && After > 0.06)
		{
			const FVector Away = (State.Ball - Player.Points[2]) * FVector(1., 0., 1.);
			Move.bSlide = !bOwner && Speeds[Index] > 3. && Away.Size() > 0.65 && Dot(Away, BallSpeed) > 0.;
		}
		if (Move.IsSlide())
		{
			// On the ground with or without the ball, and up again at a run.
			Move.bLeaving |= Move.Cursor > SlideUp;
			break;
		}
		Move.bLeaving |= Move.bMet && (Move.bSlide ? bOwner || (After > 0.45 && Speeds[Index] > 1.5) : After > 0.18);
		break;
	case EKind::Dive:
		// The simulator lets its keeper play on soon after a save.
		Move.bLeaving |= Move.bMet && (bOwner ? After > 0.10 : After > 0.30 && Speeds[Index] > 1.5);
		break;
	case EKind::Save:
	case EKind::Leap:
		Move.bLeaving |= Move.bMet && (bOwner ? After > 0.20 : After > 0.30);
		break;
	case EKind::Kick:
		Move.bLeaving |= Move.bMet && (bOwner ? After > 0.15 : Move.bSoft && After > 0.30);
		break;
	case EKind::Trap:
		// The next step follows at once when running.
		Move.bLeaving |= Move.bMet && After > 0.12;
		break;
	default:
		break;
	}
	Move.bLeaving |= Move.Cursor > Action.Last - 0.25;

	double Goal[Groups] = {};
	switch (Move.Kind)
	{
	case EKind::Kick:
		Goal[Trunk] = 0.55;
		Goal[Arms] = 0.9;
		break;
	case EKind::Header:
		Goal[Trunk] = 0.4;
		Goal[Arms] = 0.85;
		break;
	case EKind::Tackle:
		for (double& W : Goal)
		{
			W = Move.bSlide ? 1. : 0.5;
		}
		break;
	case EKind::Dive:
		for (double& W : Goal)
		{
			W = 1.;
		}
		break;
	case EKind::Save:
		// Bends over feet that stay where the simulator has them.
		Goal[Hips] = 0.8;
		Goal[Trunk] = Goal[Arms] = 0.8;
		break;
	case EKind::Leap:
		Goal[Arms] = 0.5;
		Goal[LeftLeg] = Goal[RightLeg] = 0.5;
		break;
	case EKind::Throw:
		// Bends down for the ball, then throws from the feet up.
		Goal[Hips] = Move.Clip->Name == TEXT("goalkeeper scoop") ? 0.8 : 0.;
		Goal[Trunk] = Goal[Hips] > 0. ? 0.9 : 0.8;
		Goal[Arms] = 1.;
		break;
	case EKind::Trap:
	{
		// The faster the run, the more of it stays.
		const double Calm = 1. - 0.6 * FMath::Clamp((Speeds[Index] - 1.5) / 3., 0., 1.);
		Goal[Trunk] = 0.45 * Calm;
		Goal[Arms] = 0.8 * Calm;
		break;
	}
	default:
		break;
	}
	if (Move.Kind == EKind::Kick && Move.Leg >= 0)
	{
		// A pass does not end as high as the recorded shot.
		Goal[LeftLeg + Move.Leg] = !Move.bMet ? 1. : Move.bSoft ? 0.5 : 0.8;
	}
	if (Move.Kind == EKind::Trap && Move.Leg >= 0)
	{
		Goal[LeftLeg + Move.Leg] = Goal[Arms];
	}
	// A body that is pushed, falls or gets up keeps the simulator's own movement.
	const FString& Drive = Player.Drive;
	// So does one that the simulator itself has on the ground. A dive goes there with it.
	const FVector Spine = Player.Points[1] - Player.Points[2];
	const bool bPushed = (Move.Kind != EKind::Dive && Spine.Y < 0.5 * Spine.Size()) || Drive == TEXT("fall") || Drive == TEXT("rise") || Drive == TEXT("brace") || Player.Balance < 0.5;
	const double Free = Move.bLeaving || bPushed ? 0. : Drive == TEXT("air") ? 0.5 : 1.;
	const double Quick = bPushed ? 2. : 1.;
	for (int32 G = 0; G < Groups; ++G)
	{
		const bool bHeavy = G == Hips;
		Close(Move.Weight[G], Goal[G] * Free, (bHeavy ? 5. : 6.5) * Seconds, Quick * (bHeavy ? 3. : 4.) * Seconds);
	}
	// Lets go of the old pose gently at first, as a spring does.
	const auto Left = [](double Time) { return (1. + Time / 0.06) * FMath::Exp(-Time / 0.06); };
	const float Keep = float(Left(Move.Healing + Seconds) / Left(Move.Healing));
	Move.Healing += Seconds;
	for (FVector3f& V : Move.Rest)
	{
		V *= Keep;
	}
	if (!Move.IsShown() && (Move.bLeaving || bPushed))
	{
		Move.Clip = nullptr;
		Move.Kind = EKind::None;
		return;
	}
	Sample(Move);
}

/** What the simulator says somebody is about to do. */
void FLiveActions::Follow(const FSimState& State)
{
	TArray<int32, TInlineAllocator<4>> Waiting;
	for (const FSimCue& Cue : State.Cues)
	{
		const int32 I = Cue.Player;
		const FSimPlayer& Player = State.Players[I];
		FMove& Move = Moves[I];
		Waiting.Add(I);
		if (Cue.Act == TEXT("throw") && Cue.Due)
		{
			// Picks the ball up, then throws it. The simulator lifts it in the same time.
			const double Wait = (*Cue.Due - State.Tick) / 120.;
			const bool bThrows = Wait <= 0.60;
			const TCHAR* Name = bThrows ? TEXT("throw in") : TEXT("goalkeeper scoop");
			if (Wait > 0. && Wait <= 1.60 && (!Move.Clip || Move.Kind != EKind::Throw || Move.Clip->Name != Name))
			{
				Start(Move, EKind::Throw, Name, false, bThrows ? 1.58 - Wait : 0.86 - (Wait - 1.25));
				Move.Since = Cue.Since;
				Move.Due = Cue.Due;
			}
			continue;
		}
		// The same decision is sent with every state until it is carried out.
		if (Move.Clip && Move.Since == Cue.Since)
		{
			continue;
		}
		const double Left = Cue.Due ? (*Cue.Due - State.Tick) / 120. : 0.;
		if (!Cue.Due && (IsSoft(Cue.Act) || IsHard(Cue.Act)))
		{
			int32 Side;
			NearFoot(Player, State.Ball, Side);
			if (Cue.Act == TEXT("knock"))
			{
				Start(Move, EKind::Kick, Side ? TEXT("kick soccerball (2)") : TEXT("kick soccerball"), false, Side ? 0.03 : 0.05);
			}
			else
			{
				// The simulator leaves time for the whole back-swing: see gesture.rs.
				const bool bRuns = Speeds[I] > 1.2;
				const bool bSoft = IsSoft(Cue.Act);
				Start(Move, EKind::Kick, bRuns ? TEXT("strike foward jog") : TEXT("soccer penalty kick"), Side == 0,
					bRuns ? (bSoft ? 0.24 : 0.17) : (bSoft ? 0.52 : 0.45));
				Move.bSoft = bSoft;
			}
			Move.Since = Cue.Since;
		}
		else if (Cue.Due && IsPlaced(Cue.Act) && Left > 0. && Left <= 0.30)
		{
			const bool bSoft = Cue.Act == TEXT("kickoff") || Cue.Act == TEXT("halftime") || Cue.Act == TEXT("goal");
			Start(Move, EKind::Kick, bSoft ? TEXT("kick soccerball (2)") : TEXT("soccer penalty kick"), false,
				bSoft ? FMath::Max(0.03, 0.25 - Left) : 0.75 - Left);
			Move.Since = Cue.Since;
			Move.Due = Cue.Due;
		}
		else if (Cue.Due && (Cue.Act == TEXT("jump_header") || Cue.Act == TEXT("stand_header")) && Left > 0. && Left <= 0.45)
		{
			const bool bHigh = Cue.Act == TEXT("jump_header");
			Start(Move, EKind::Header, bHigh ? TEXT("header soccerball (2)") : TEXT("header soccerball"), false, (bHigh ? 1.25 : 0.91) - Left);
			Move.Since = Cue.Since;
			Move.Due = Cue.Due;
		}
	}
	for (int32 I = 0; I < Moves.Num(); ++I)
	{
		// The decision was dropped, or another player got there first.
		FMove& Move = Moves[I];
		if (Move.Clip && Move.Since != INDEX_NONE && !Move.bMet && !Waiting.Contains(I) && (!Move.Due || *Move.Due > State.Tick))
		{
			Move.bLeaving = true;
		}
	}
}

/** What has happened since the last state. */
void FLiveActions::Listen(const FSimState& State)
{
	for (const FSimEvent& Event : State.Events)
	{
		const int32 I = Event.Player;
		if (!Moves.IsValidIndex(I))
		{
			continue;
		}
		FMove& Move = Moves[I];
		const FSimPlayer& Player = State.Players[I];
		const double Late = FMath::Clamp((State.Tick - Event.Tick) / 120., 0., 0.034);
		int32 Part = INDEX_NONE;
		for (const FSimContact& Contact : State.Contacts)
		{
			if (Contact.Player == I && Contact.Tick == Event.Tick)
			{
				Part = Contact.Part;
			}
		}
		const bool bSoft = IsSoft(Event.Kind);
		if (bSoft || IsHard(Event.Kind))
		{
			if (I % State.TeamSize == 0 && LastOwner == I && LastBall.Y > 0.3)
			{
				// Out of the keeper's hands.
				const bool bKick = Event.Kind == TEXT("long");
				Start(Move, bKick ? EKind::Kick : EKind::Throw, bKick ? TEXT("goalkeeper drop kick") : TEXT("goalkeeper overhand throw"), false, 0.);
				Meet(Move, INDEX_NONE, Late);
				continue;
			}
			if (Part != INDEX_NONE && Part != 3 && Part != 4)
			{
				continue;
			}
			const bool bPlaced = Part == INDEX_NONE && Move.Kind == EKind::Kick && !Move.bMet && Move.Due;
			int32 Side = Part == INDEX_NONE ? Move.Leg : Part - 3;
			if (Part == INDEX_NONE && !bPlaced)
			{
				// Without contact physics the simulator does not say which foot it was.
				NearFoot(Player, LastBall, Side);
			}
			if (Move.Kind != EKind::Kick || Move.bMet || Move.Leg != Side)
			{
				const bool bRuns = Speeds[I] > 1.2;
				const bool bKnock = Event.Kind == TEXT("knock");
				Start(Move, EKind::Kick, bKnock ? (Side ? TEXT("kick soccerball (2)") : TEXT("kick soccerball"))
					: bRuns ? TEXT("strike foward jog") : TEXT("soccer penalty kick"), !bKnock && Side == 0, 0.);
				Move.bSoft = bSoft;
			}
			Meet(Move, bPlaced ? INDEX_NONE : 3 + Side, Late);
			if (bPlaced)
			{
				Move.Spot = LastBall - FaceOf(Player) * 0.16 - FVector(0., 0.04, 0.);
				Move.SpotGrip = 1.;
			}
		}
		else if (Event.Kind == TEXT("throw_in") && Move.Kind == EKind::Throw)
		{
			Meet(Move, INDEX_NONE, Late);
		}
		else if (Event.Kind == TEXT("header") && (Part <= 0))
		{
			if (I % State.TeamSize == 0)
			{
				// A keeper who heads it has the arms up for a catch.
				if (Move.Kind != EKind::Leap || Move.bMet)
				{
					Start(Move, EKind::Leap, TEXT("goalkeeper catch (4)"), false, 0.);
				}
			}
			else if (Move.Kind != EKind::Header || Move.bMet)
			{
				Start(Move, EKind::Header, LastBall.Y > 1.95 ? TEXT("header soccerball (2)") : TEXT("header soccerball"), false, 0.);
			}
			Meet(Move, 0, Late);
		}
		else if (Event.Kind == TEXT("parry") || Event.Kind == TEXT("punch") || Event.Kind == TEXT("catch"))
		{
			const bool bSaving = Move.Kind == EKind::Dive || Move.Kind == EKind::Save || Move.Kind == EKind::Leap;
			if (Move.Kind == EKind::Dive && Move.bMet && !Move.bLeaving && Move.Cursor < Move.Action->Key + 0.5)
			{
				// Later than it looked. The keeper is in the air or landing already.
				Move.Grip[5] = Move.Grip[6] = 1.;
				continue;
			}
			if (!bSaving || Move.bMet)
			{
				const bool bHigh = LastBall.Y > 1.45;
				Start(Move, bHigh ? EKind::Leap : EKind::Save, bHigh ? TEXT("goalkeeper catch (4)") : LastBall.Y < 0.55 ? TEXT("goalkeeper scoop")
					: LastBall.Y < 1.02 ? TEXT("goalkeeper catch") : TEXT("goalkeeper catch (2)"), false, 0.);
			}
			Meet(Move, Part, Late);
			Move.Grip[5] = Move.Grip[6] = 1.;
		}
		else if (Event.Kind == TEXT("tackle") && (Part == 3 || Part == 4 || Part == INDEX_NONE))
		{
			int32 Side = Part - 3;
			if (Part == INDEX_NONE)
			{
				NearFoot(Player, LastBall, Side);
			}
			const bool bDown = Move.IsSlide() && !Move.bLeaving;
			const FVector Way = (LastBall - Player.Points[2]) * FVector(1., 0., 1.);
			if (!bDown && Speeds[I] > SlideLeast && Dot(Way, FaceOf(Player)) > 0.5 * Way.Size() && Bank->Actions.Contains(SlideName))
			{
				Start(Move, EKind::Tackle, SlideName, Side == 1, 0.);
				Move.bSlide = true;
				Meet(Move, INDEX_NONE, Late);
			}
			else if (!bDown)
			{
				Start(Move, EKind::Tackle, TEXT("soccer tackle (2)"), Side == 0, 0.);
				Meet(Move, 3 + Side, Late);
			}
			else
			{
				// Down already. Going back to the key moment would show.
				Move.bMet = true;
			}
		}
	}
	for (const FSimContact& Touch : State.Touches)
	{
		const int32 I = Touch.Player;
		if (!Moves.IsValidIndex(I) || I % State.TeamSize == 0 || Touch.Part < 2 || Touch.Part > 4)
		{
			// The chest has no recording. The simulator's own pose shows it.
			continue;
		}
		FMove& Move = Moves[I];
		if (Move.Clip && Move.Kind != EKind::Trap && !Move.bLeaving)
		{
			continue;
		}
		const double Late = FMath::Clamp((State.Tick - Touch.Tick) / 120., 0., 0.034);
		int32 Side = Touch.Part - 3;
		if (Touch.Part == 2)
		{
			NearFoot(State.Players[I], State.Ball, Side);
			Start(Move, EKind::Trap, Side ? TEXT("kneeing soccerball (2)") : TEXT("kneeing soccerball"), false, 0.);
			Meet(Move, INDEX_NONE, Late);
			continue;
		}
		if (Move.Kind != EKind::Trap || Move.bMet || Move.Leg != Side)
		{
			Start(Move, EKind::Trap, TEXT("receive soccerball"), Side == 1, 0.);
		}
		Meet(Move, INDEX_NONE, Late);
	}
	// Every touch is where the simulator has it, whatever else is playing.
	for (const FSimContact& Contact : State.Contacts)
	{
		if (Moves.IsValidIndex(Contact.Player) && Contact.Part >= 0)
		{
			FMove& Move = Moves[Contact.Player];
			if (Move.IsSlide() && Contact.Part > 2 && Contact.Part < 5)
			{
				// The simulator dribbles on already. That would tear the legs from the grass.
				continue;
			}
			Move.Grip[Contact.Part] = 1.;
			// Back to running with the ball.
			Move.bLeaving |= Move.Kind == EKind::Kick && Move.bMet && Move.Cursor > Move.Action->Key + 0.08;
		}
	}
}

/** Where the ball is flying, for those the simulator sends no decision for. */
void FLiveActions::Watch(const FSimState& State, int32 Index)
{
	FMove& Move = Moves[Index];
	const FSimPlayer& Player = State.Players[Index];
	const bool bKeeper = Index % State.TeamSize == 0;
	const bool bSaving = Move.Clip && !Move.bMet && Move.Since == INDEX_NONE && Move.Due;
	if ((Move.Clip && !Move.bLeaving && !bSaving) || State.Owner != INDEX_NONE)
	{
		return;
	}
	const FVector Flat(1., 0., 1.);
	const FVector Gap = (Player.Points[bKeeper ? 2 : 0] - State.Ball) * Flat;
	const FVector Pace = BallSpeed * Flat;
	const double Time = Dot(Gap, Pace) / FMath::Max(0.01, Pace.SizeSquared());
	if (Time < 0.02 || Time > 0.45)
	{
		return;
	}
	const FVector Miss = State.Ball + Pace * Time - Player.Points[bKeeper ? 2 : 0];
	const double Height = State.Ball.Y + BallSpeed.Y * Time - 4.905 * Time * Time;
	const int32 Due = State.Tick + FMath::RoundToInt32(Time * 120.);
	if (bSaving && !(Player.Phase == TEXT("rise") && Move.Kind != EKind::Leap && bKeeper))
	{
		Move.Due = Due;
		return;
	}
	if (!bKeeper)
	{
		if (Player.Phase == TEXT("rise") && (Miss * Flat).Size() < 0.6 && FMath::Abs(Height - Player.Points[0].Y) < 0.9)
		{
			Start(Move, EKind::Header, TEXT("header soccerball (2)"), false, 1.25 - Time);
			Move.Due = Due;
		}
		else if (Player.Phase != TEXT("rise") && Height < 0.45 && Pace.Size() > 3. && Time < 0.35)
		{
			// A ball along the grass to the nearest player: the foot gets ready for it.
			const double Off = (Miss * Flat).Size();
			bool bNearest = Off < 0.7;
			for (int32 I = 0; I < State.Players.Num() && bNearest; ++I)
			{
				bNearest = I == Index || FVector::Dist2D(FVector(State.Players[I].Points[2].X, State.Players[I].Points[2].Z, 0.), FVector(State.Ball.X, State.Ball.Z, 0.))
					>= FVector::Dist2D(FVector(Player.Points[2].X, Player.Points[2].Z, 0.), FVector(State.Ball.X, State.Ball.Z, 0.));
			}
			if (bNearest)
			{
				int32 Side;
				NearFoot(Player, State.Ball + Pace * Time, Side);
				Start(Move, EKind::Trap, TEXT("receive soccerball"), Side == 1, 1.13 - Time);
				Move.Due = Due;
			}
		}
		return;
	}
	if (Player.Phase == TEXT("rise"))
	{
		Start(Move, EKind::Leap, TEXT("goalkeeper catch (4)"), false, FMath::Max(0.45, 0.84 - Time));
		Move.Due = Due;
		return;
	}
	const double Side = Dot(Miss, Cross(Up, FaceOf(Player)));
	const double Ahead = Dot(Gap, FaceOf(Player));
	// Only balls hit at the keeper from the front. Anything slow is picked up on foot, for
	// anything high the simulator jumps.
	if (Pace.Size() < 9. || Ahead > 0. || (Miss * Flat).Size() > 2.6 || Height > 1.7)
	{
		return;
	}
	if (FMath::Abs(Side) > 0.48)
	{
		// One dive is recorded low to the left, the other high to the right.
		const bool bLow = Height < 1.;
		const bool bQuick = Bank->Actions.Contains(TEXT("goalkeeper diving save (quick)")) && Bank->Actions.Contains(TEXT("goalkeeper diving save (2) (quick)"));
		Start(Move, EKind::Dive, bLow ? (bQuick ? TEXT("goalkeeper diving save (quick)") : TEXT("goalkeeper diving save"))
			: bQuick ? TEXT("goalkeeper diving save (2) (quick)") : TEXT("goalkeeper diving save (2)"),
			(Side > 0.) != bLow, FMath::Max(0.40, (bLow ? 1.05 : 0.95) - Time));
	}
	else if (Height < 0.75 && Pace.Size() > 14.)
	{
		Start(Move, EKind::Dive, TEXT("goalkeeper body block"), Side < 0., FMath::Max(0.35, 0.87 - Time));
	}
	else
	{
		const TCHAR* Name = Height < 0.55 ? TEXT("goalkeeper scoop") : Height < 1.02 ? TEXT("goalkeeper catch") : TEXT("goalkeeper catch (2)");
		const double Key = Height < 0.55 ? 0.86 : Height < 1.02 ? 0.90 : 0.38;
		Start(Move, EKind::Save, Name, false, FMath::Max(0.05, Key - Time));
	}
	Move.Due = Due;
}

/** Somebody at full pace about to reach a ball that an opponent has: down for it. */
void FLiveActions::Lunge(const FSimState& State, int32 Index)
{
	FMove& Move = Moves[Index];
	const FSimPlayer& Player = State.Players[Index];
	if (Index % State.TeamSize == 0 || State.Owner == INDEX_NONE || State.Owner / State.TeamSize == Index / State.TeamSize
		|| (Move.Clip && (Move.Kind == EKind::Tackle || !Move.bLeaving)) || Speeds[Index] < SlidePace || BallPace.Size() > 12.
		|| State.Ball.Y > 0.4 || Player.Balance < 0.7 || !Bank->Actions.Contains(SlideName))
	{
		return;
	}
	const FVector Flat(1., 0., 1.);
	const FVector Gap = (State.Ball - Player.Points[2]) * Flat;
	const FVector Closing = Paces[Index] - BallPace * Flat;
	const double Pace = Closing.Size();
	if (Pace < 1.5 || Dot(Gap, FaceOf(Player)) < 0.8 * Gap.Size() || Cross(Gap, Closing).Size() > 0.4 * Pace)
	{
		return;
	}
	// The foot gets there well before the hips.
	const double Time = (Dot(Gap, Closing) / Pace - 0.4) / Pace;
	if (Time <= 0. || Time > 0.18)
	{
		return;
	}
	int32 Side;
	NearFoot(Player, State.Ball, Side);
	Start(Move, EKind::Tackle, SlideName, Side == 1, 0.23 - Time);
	Move.bSlide = true;
	Move.Due = State.Tick + FMath::RoundToInt32(Time * 120.);
}

void FLiveActions::Update(const FSimState& State)
{
	if (!Bank || State.Tick == LastTick)
	{
		return;
	}
	const int32 Elapsed = State.Tick - LastTick;
	const bool bFresh = LastTick == INDEX_NONE || Elapsed < 0 || Elapsed > 8 || Moves.Num() != State.Players.Num();
	const double Seconds = Elapsed / 120.;
	if (bFresh)
	{
		Moves.Reset();
		Moves.SetNum(State.Players.Num());
		Roots.Init(FVector::ZeroVector, State.Players.Num());
		Speeds.Init(0., State.Players.Num());
		Paces.Init(FVector::ZeroVector, State.Players.Num());
	}
	const FVector Flown = State.Ball - LastBall;
	BallSpeed = bFresh || Flown.Size() > 3. ? FVector::ZeroVector : Flown / Seconds;
	BallPace = bFresh || Flown.Size() > 3. ? FVector::ZeroVector : FMath::Lerp(BallPace, BallSpeed, 0.4);
	for (int32 I = 0; I < Moves.Num(); ++I)
	{
		const FVector Root = State.Players[I].Points[2] * FVector(1., 0., 1.);
		const FVector Went = Root - Roots[I];
		const double Step = Went.Size();
		Roots[I] = Root;
		if (bFresh || Step > 1.)
		{
			// Placed anew for a restart.
			Moves[I] = FMove();
			Speeds[I] = 0.;
			Paces[I] = FVector::ZeroVector;
			continue;
		}
		Speeds[I] = FMath::Lerp(Speeds[I], Step / Seconds, 0.4);
		Paces[I] = FMath::Lerp(Paces[I], Went / Seconds, 0.4);
		Advance(Moves[I], State, I, Seconds);
	}
	if (!bFresh)
	{
		Follow(State);
		for (int32 I = 0; I < Moves.Num(); ++I)
		{
			Watch(State, I);
			Lunge(State, I);
		}
		Listen(State);
	}
	LastTick = State.Tick;
	LastOwner = State.Owner;
	LastBall = State.Ball;
}

FLivePose FLiveActions::Apply(const FLivePose& Base, const FSimPlayer& Player, int32 Index)
{
	if (!Moves.IsValidIndex(Index) || !Moves[Index].IsShown())
	{
		return Base;
	}
	FMove& Move = Moves[Index];
	FLivePose Out = Base;
	double W[Groups];
	for (int32 G = 0; G < Groups; ++G)
	{
		W[G] = FMath::SmoothStep(0., 1., Move.Weight[G]);
	}
	const FAxes Flat = {Cross(Up, Base.Face), Up, Base.Face};
	const auto Clip = [&](int32 J) { return Flat.Turn(FVector(Move.Pose[J]) * Fit); };
	const FVector Root = Base.At[0] * FVector(1., 0., 1.);
	const FVector Seat = Clip(0);

	// A part that meets the ball takes the trunk back to the simulator with it.
	const double Held = FMath::Max3(Move.Grip[0], Move.Grip[1], Move.Grip[2]);
	W[Hips] *= 1. - Held;
	W[Trunk] *= 1. - Held;
	Out.At[0] = FMath::Lerp(Base.At[0], Root + Seat, W[Hips]);
	const FVector Shoulders = Clip(5) - Clip(8);
	const FVector Skull = (Clip(3) + Clip(4)) * 0.5;
	const FVector Spine[] = {FVector::ZeroVector, Clip(1) - Seat, Clip(2) - Seat, Skull - Seat};
	for (int32 B = 1; B < 4; ++B)
	{
		Out.At[B] = Out.At[0] + FMath::Lerp(Base.At[B] - Base.At[0], Spine[B], W[Trunk]);
	}
	const FAxes Chest = Beside(Clip(2) - Seat, Shoulders);
	Out.Axes[0] = Between(Base.Axes[0], Beside(Clip(1) - Seat, Clip(11) - Clip(15)), FMath::Max(W[Hips], 0.7 * W[Trunk]), Move.Turns[0]);
	Out.Axes[1] = Between(Base.Axes[1], Chest, W[Trunk], Move.Turns[1]);
	Out.Axes[2] = Between(Base.Axes[2], Beside(Spine[3] - Spine[2], Shoulders), W[Trunk], Move.Turns[2]);
	Out.Axes[3] = Between(Base.Axes[3], Beside(Clip(4) - Clip(3), Shoulders), W[Trunk], Move.Turns[3]);

	// A keeper at full stretch goes with the hands.
	Move.Pull *= 0.75;
	for (int32 B = 0; B < 4; ++B)
	{
		Out.At[B] += Move.Pull;
	}
	if (FMath::Max(Move.Grip[5], Move.Grip[6]) > 0.)
	{
		for (int32 J = 0; J < 2; ++J)
		{
			const FVector Shoulder = Out.At[1] + Out.Axes[1].Turn(Base.Axes[1].Inverse().Turn(Base.At[4 + 3 * J] - Base.At[1]));
			const FVector Way = Base.At[6 + 3 * J] - Shoulder;
			const FVector Pull = Way.GetSafeNormal() * FMath::Max(0., Way.Size() - 0.574) * Move.Grip[5 + J];
			Move.Pull += Pull;
			for (int32 B = 0; B < 4; ++B)
			{
				Out.At[B] += Pull;
			}
		}
	}

	for (int32 J = 0; J < 2; ++J)
	{
		const int32 A = 4 + 3 * J;
		const int32 K = 5 + 3 * J;
		const double Side = 1. - 2. * J;
		const FVector Shoulder = Out.At[1] + Out.Axes[1].Turn(Base.Axes[1].Inverse().Turn(Base.At[A] - Base.At[1]));
		const FVector Carry = Shoulder - Base.At[A];
		const FVector Span = ((Clip(K + 2) - Clip(K))).GetClampedToMaxSize(0.574);
		FVector Wrist = FMath::Lerp(Base.At[A + 2] + Carry, Shoulder + Span, W[Arms]);
		Wrist.Y = FMath::Max(Wrist.Y, FMath::Min(Base.At[A + 2].Y, 0.045));
		Wrist = FMath::Lerp(Wrist, Base.At[A + 2], Move.Grip[5 + J]);
		if (Move.Carry > 0.)
		{
			// A hand on either side of the ball, as far as the arm goes.
			const FVector Hold = Move.Ball + Flat.X * (0.13 * Side) - Base.Face * 0.03 - Shoulder;
			Wrist = FMath::Lerp(Wrist, Shoulder + Hold.GetClampedToMaxSize(0.574), FMath::SmoothStep(0., 1., Move.Carry));
		}
		// Blend where the elbow points, then close the arm on equal links.
		const FVector Before = (Base.At[A + 1] - (Base.At[A] + Base.At[A + 2]) * 0.5).GetSafeNormal(1e-4);
		const double Turn = W[Arms] * (1. - Move.Grip[5 + J]);
		// Between opposite sides an elbow goes round the outside, not through the arm. An arm that
		// is nearly straight says little about where its elbow points.
		const FVector Outside = Out.Axes[1].Turn(FVector(0.6 * Side, -0.4, -0.6));
		const FVector Bow = Clip(K + 1) - (Clip(K) + Clip(K + 2)) * 0.5;
		const FVector Guide = (FMath::Lerp(Outside, Bow.GetSafeNormal(1e-4), FMath::Clamp(Bow.Size() / 0.12, 0., 1.)) + Outside * 0.5).GetSafeNormal(1e-4);
		const FVector Bend = Swing(Move.Poles[J], FMath::Lerp(Before, Guide, Turn) + Outside * (1.6 * Turn * (1. - Turn)), Wrist - Shoulder);
		const double Link = (FVector::Dist(Base.At[A], Base.At[A + 1]) + FVector::Dist(Base.At[A + 1], Base.At[A + 2])) * 0.5;
		const FVector Closed = Joint(Shoulder, Wrist, Bend, Link);
		const double Moved = FMath::SmoothStep(0., 0.10, FVector::Dist(Wrist - Shoulder, Base.At[A + 2] - Base.At[A]));
		FVector Elbow = FMath::Lerp(Base.At[A + 1] + Carry, Closed, Moved);
		Elbow.Y = FMath::Max(Elbow.Y, 0.045);
		const FVector Ahead = Out.Axes[1].Z;
		Out.Palms[J] = Base.Palms[J] * (1. - W[Arms]);
		Out.At[A] = Shoulder;
		Out.At[A + 1] = Elbow;
		Out.At[A + 2] = Wrist;
		Out.Axes[A] = Along(Elbow - Shoulder, Ahead);
		Out.Axes[A + 1] = Out.Axes[A + 2] = Along(Wrist - Elbow, Ahead);

		const int32 L = 10 + 3 * J;
		const int32 N = 11 + 4 * J;
		const FVector Hip = Out.At[0] + Out.Axes[0].Turn(Base.Axes[0].Inverse().Turn(Base.At[L] - Base.At[0]));
		const double Grip = FMath::SmoothStep(0., 1., Move.Grip[3 + J]);
		const double Share = W[LeftLeg + J] * (1. - Grip);
		// The boot of the clip: its toe joint lies lower than its ankle when it stands flat.
		const FVector Shin = Clip(N + 1) - Clip(N + 2);
		const FVector Foot = Clip(N + 3) - Clip(N + 2);
		const FVector Left = Cross(Shin, Foot).GetSafeNormal(1e-6, Flat.X);
		FAxes Boot;
		Boot.X = Left;
		// A straight leg and foot, as when two poses blend, leave the side open.
		Boot.Z = FAxes::Around(Left, -FootPitch).Turn(Slide(Foot, Left).GetSafeNormal(1e-6, Flat.Z));
		Boot.X = Cross(Cross(Boot.Z, Left), Boot.Z).GetSafeNormal(1e-6, Flat.X);
		Boot.Y = Cross(Boot.Z, Boot.X);
		const FVector Anchor(0., Base.ToeHeight, 0.11);
		const FVector Toe = Out.At[0] + Clip(N + 2) - Seat - Boot.Y * AnkleDrop + Boot.Turn(Anchor);
		Boot = Between(Base.Axes[L + 2], Boot, Share, Move.Turns[4 + J]);
		FVector Tip = FMath::Lerp(Base.Toe(J), Toe, Share);
		if (Move.SpotGrip > 0. && J == Move.Leg)
		{
			Tip = FMath::Lerp(Tip, Move.Spot, Move.SpotGrip);
		}
		FVector Ankle = Tip - Boot.Turn(Anchor);
		const bool bFree = Share > 0. || (Move.SpotGrip > 0. && J == Move.Leg);
		if (bFree && Grip < 1.)
		{
			// Not further than the leg, not below the grass.
			const FVector Way = Ankle - Hip;
			const FVector Near = Hip + Way.GetClampedToMaxSize(0.898);
			Ankle = FMath::Lerp(Near, Ankle, Grip);
			Ankle.Y += FMath::Max(0., -(Ankle.Y + Bottom(Boot)));
		}
		else
		{
			const FAxes Rolled = Roll(Hip, Ankle, Boot);
			const FVector Raised = Tip - Rolled.Turn(Anchor);
			if (Raised.Y + Bottom(Rolled) >= 0.)
			{
				Boot = Rolled;
				Ankle = Raised;
			}
		}
		const FVector Was = Base.At[L + 1] - (Base.At[L] + Base.At[L + 2]) * 0.5;
		const FVector Bent = Clip(N + 1) - (Clip(N) + Clip(N + 2)) * 0.5;
		const FVector Knees = Was.GetSafeNormal(1e-4, Base.Face);
		// Getting up from a slide, a knee that is pushed out of the grass would change sides.
		const FVector Lift = Up * (Move.IsSlide() ? 0.8 * Share : 0.);
		const FVector Pole = Swing(Move.Poles[2 + J], FMath::Lerp(Knees, Bent.GetSafeNormal(1e-4, Base.Face), Share) + Base.Face * (1.6 * Share * (1. - Share)) + Lift, Ankle - Hip);
		const FVector Knee = AbovePitch(Joint(Hip, Ankle, Pole, Limb), Hip, Ankle, 0.045);
		Out.At[L] = Hip;
		Out.At[L + 1] = Knee;
		Out.At[L + 2] = Ankle;
		Out.Axes[L] = Along(Knee - Hip, Base.Face);
		Out.Axes[L + 1] = Along(Ankle - Knee, Base.Face);
		Out.Axes[L + 2] = Boot;
	}
	return Out;
}
