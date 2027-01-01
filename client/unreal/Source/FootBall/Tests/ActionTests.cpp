#include "Body/LiveAction.h"
#include "HAL/PlatformTime.h"
#include "Misc/AutomationTest.h"
#include "Sim/SimState.h"
#include "Tests/Recordings.h"

#if WITH_DEV_AUTOMATION_TESTS

namespace
{
	using EKind = FLiveActions::EKind;
	constexpr int32 Kinds = 9;
	const TCHAR* const KindNames[Kinds] = {TEXT("none"), TEXT("kick"), TEXT("header"), TEXT("tackle"), TEXT("dive"), TEXT("save"), TEXT("leap"), TEXT("throw"), TEXT("trap")};

	/** The seven marks of the simulator as the pose has them. */
	FVector Mark(const FLivePose& Pose, int32 Part)
	{
		return Part == 0 ? Pose.At[3] : Part == 1 ? Pose.At[1] : Part == 2 ? Pose.At[0] : Part < 5 ? Pose.Toe(Part - 3) : Pose.At[6 + 3 * (Part - 5)];
	}

	/** How far a joint moves in the clip itself during the state before the cursor. */
	double Recorded(const FLiveActions::FMove& Move, int32 Part)
	{
		if (!Move.Clip)
		{
			return 0.;
		}
		static constexpr int32 Joint[] = {0, 1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15, 16, 17};
		static constexpr int32 Other[] = {0, 1, 2, 3, 8, 9, 10, 5, 6, 7, 15, 16, 17, 11, 12, 13};
		const int32 J = Move.bMirror ? Other[Part] : Joint[Part];
		const auto At = [&](double Time)
		{
			return Move.Clip->Poses[FMath::Clamp(FMath::RoundToInt32(Time * Move.Clip->Rate), 0, Move.Clip->Poses.Num() - 1)][J];
		};
		return FVector3f::Dist(At(Move.Cursor), At(Move.Cursor - 1. / 30.)) * 94.;
	}

	struct FFindings
	{
		int32 Shown[Kinds] = {};
		int32 Started[Kinds] = {};
		int32 Slides = 0, Touches = 0, Unseen = 0, Invalid = 0;
		FString SoleAt;
		double Touch = 0, Foot = 0, Sole = 1, Long = 0, Slip = 0, OwnSlip = 0;
		/** How much further a joint goes within one state than without the move and in its clip together, and by how much that stands out from the states around it. */
		double Change[Kinds] = {};
		double Jump[Kinds] = {};
		/** The same for the simulator's own movement, to compare. */
		double OwnJump = 0;
		FString JumpAt[Kinds];
		FString Worst[Kinds], Where, LongAt, FootAt, SlipAt;
		double Milliseconds = 0, Slowest = 0;
	};

	FFindings Play(const TArray<FSimState>& All, const FMotionBank& Bank)
	{
		FFindings F;
		const int32 Count = All[0].Players.Num();
		TArray<FLiveBody> Bodies;
		FLiveActions Actions(&Bank);
		for (int32 I = 0; I < Count; ++I)
		{
			Bodies.Emplace(I % All[0].TeamSize ? &Bank : nullptr);
		}
		TArray<FLivePose> Was, WasBase;
		Was.SetNum(Count);
		WasBase.SetNum(Count);
		TArray<double> Steps;
		Steps.SetNumZeroed(Count * FLivePose::Count * 2);
		TArray<double> OwnSteps;
		OwnSteps.SetNumZeroed(Steps.Num());
		TArray<int32> LastKind;
		LastKind.SetNumZeroed(Count);
		TArray<EKind> Before;
		Before.Init(EKind::None, Count);
		TArray<FVector> Plant;
		Plant.SetNumZeroed(Count * 4);
		TArray<bool> Planted;
		Planted.SetNumZeroed(Count * 2);
		for (const FSimState& State : All)
		{
			TArray<FLivePose> Bases, Poses;
			double Spent = -FPlatformTime::Seconds();
			Actions.Update(State);
			Spent += FPlatformTime::Seconds();
			for (int32 I = 0; I < Count; ++I)
			{
				Bases.Add(Bodies[I].Stream(State.Players[I], State.Tick));
			}
			Spent -= FPlatformTime::Seconds();
			for (int32 I = 0; I < Count; ++I)
			{
				Poses.Add(Actions.Apply(Bases[I], State.Players[I], I));
			}
			Spent += FPlatformTime::Seconds();
			F.Milliseconds += Spent * 1000. / All.Num();
			F.Slowest = FMath::Max(F.Slowest, Spent * 1000.);
			for (int32 I = 0; I < Count; ++I)
			{
				const FLiveActions::FMove& Move = Actions.Move(I);
				const FLivePose& Pose = Poses[I];
				const FLivePose& Base = Bases[I];
				const int32 Kind = int32(Move.IsShown() ? Move.Kind : EKind::None);
				const FString At = FString::Printf(TEXT("tick %d, player %d"), State.Tick, I);
				const bool bAway = FVector::Dist(Base.At[0], WasBase[I].At[0]) > 1.;
				++F.Shown[Kind];
				F.Started[Kind] += Kind && EKind(Kind) != Before[I];
				F.Slides += Move.bSlide && Move.Cursor > 0.60 && Move.Cursor < 0.634;
				if (Kind)
				{
					F.Invalid += !Pose.IsValid();
					LastKind[I] = Kind;
				}
				const int32 Named = LastKind[I];
				for (int32 B = 0; B < FLivePose::Count; ++B)
				{
					double* Past = &Steps[2 * (I * FLivePose::Count + B)];
					const FVector Root = Base.At[0] - WasBase[I].At[0];
					const double Step = bAway ? 0. : FMath::Max(0., FVector::Dist(Pose.At[B] - Root, Was[I].At[B]) - FVector::Dist(Base.At[B] - Root, WasBase[I].At[B])) * 100.
						- Recorded(Move, B);
					const FString Note = Step > F.Change[Named] || Past[1] - FMath::Max(Past[0], Step) > F.Jump[Named]
						? FString::Printf(TEXT("%s, part %d, %s at %.2f"), *At, B, Move.Action ? Move.Action->Name : TEXT("end"), Move.Cursor) : FString();
					if (Step > F.Change[Named])
					{
						F.Change[Named] = Step;
						F.Worst[Named] = Note;
					}
					const double Jump = Past[1] - FMath::Max(Past[0], Step);
					if (Jump > F.Jump[Named])
					{
						F.Jump[Named] = Jump;
						F.JumpAt[Named] = TEXT("before ") + Note;
					}
					Past[0] = Past[1];
					Past[1] = Step;
					double* Own = &OwnSteps[2 * (I * FLivePose::Count + B)];
					const double OwnStep = bAway ? 0. : FVector::Dist(Base.At[B] - Root, WasBase[I].At[B]) * 100.;
					F.OwnJump = FMath::Max(F.OwnJump, Own[1] - FMath::Max(Own[0], OwnStep));
					Own[0] = Own[1];
					Own[1] = OwnStep;
				}
				for (int32 J = 0; J < 2; ++J)
				{
					if (Kind)
					{
						if (Pose.Sole(J) < F.Sole)
						{
							F.Sole = Pose.Sole(J);
							F.SoleAt = At + FString::Printf(TEXT(" %s %.2f"), Move.Action->Name, Move.Cursor);
						}
						if (Move.Kind == EKind::Kick && J != Move.Leg && Move.Weight[FLiveActions::LeftLeg + J] <= 0.)
						{
							const double Off = FVector::Dist(Pose.Toe(J), Base.Toe(J)) * 100.;
							if (Off > F.Foot)
							{
								F.Foot = Off;
								F.FootAt = At;
							}
						}
						for (int32 L = 0; L < 2; ++L)
						{
							const double Off = FMath::Abs(FVector::Dist(Pose.At[10 + 3 * J + L], Pose.At[11 + 3 * J + L]) - 0.452) * 100.
								- FMath::Abs(FVector::Dist(Base.At[10 + 3 * J + L], Base.At[11 + 3 * J + L]) - 0.452) * 100.;
							if (Off > F.Long)
							{
								F.Long = Off;
								F.LongAt = At + FString::Printf(TEXT(" %s %.2f"), Move.Action->Name, Move.Cursor);
							}
						}
					}
					// A foot that stands on the grass: how far it drifts before it lifts.
					const int32 P = 2 * I + J;
					const bool bDown = Base.Toe(J).Y < 0.0905 && FVector::Dist(Base.Toe(J), WasBase[I].Toe(J)) < 0.01
						&& Move.Weight[FLiveActions::LeftLeg + J] <= 0.;
					if (!bDown || !Planted[P])
					{
						Plant[2 * P] = Base.Toe(J);
						Plant[2 * P + 1] = Pose.Toe(J);
					}
					else if (Move.Kind == EKind::Kick && Kind && J != Move.Leg)
					{
						F.OwnSlip = FMath::Max(F.OwnSlip, FVector::Dist(Base.Toe(J), Plant[2 * P]) * 100.);
						const double Slip = (FVector::Dist(Pose.Toe(J), Plant[2 * P + 1]) - FVector::Dist(Base.Toe(J), Plant[2 * P])) * 100.;
						if (Slip > F.Slip)
						{
							F.Slip = Slip;
							F.SlipAt = At;
						}
					}
					Planted[P] = bDown;
				}
				Before[I] = EKind(Kind);
			}
			for (const FSimContact& Contact : State.Contacts)
			{
				// A slide has its own test: the ball is at the leading foot, not at the simulator's.
				if (Contact.Part < 0 || !Poses.IsValidIndex(Contact.Player) || (Actions.Move(Contact.Player).IsSlide() && (Contact.Part == 3 || Contact.Part == 4)))
				{
					continue;
				}
				++F.Touches;
				const double Off = FVector::Dist(Mark(Poses[Contact.Player], Contact.Part), State.Players[Contact.Player].Points[Contact.Part]) * 100.;
				if (Off > F.Touch)
				{
					F.Touch = Off;
					F.Where = FString::Printf(TEXT("tick %d, player %d, %s with part %d"), State.Tick, Contact.Player, *Contact.Action, Contact.Part);
				}
			}
			for (const FSimEvent& Event : State.Events)
			{
				static const TSet<FString> Wanted = {TEXT("pass"), TEXT("through"), TEXT("cutback"), TEXT("one_two"), TEXT("long"), TEXT("cross"),
					TEXT("shot"), TEXT("knock"), TEXT("header"), TEXT("tackle"), TEXT("parry"), TEXT("punch"), TEXT("catch"), TEXT("throw_in")};
				if (Wanted.Contains(Event.Kind) && Poses.IsValidIndex(Event.Player))
				{
					F.Unseen += Actions.Move(Event.Player).Kind == EKind::None;
					if (Event.Kind == TEXT("parry") || Event.Kind == TEXT("punch") || Event.Kind == TEXT("catch"))
					{
						for (int32 Part = 5; Part < 7; ++Part)
						{
							++F.Touches;
							F.Touch = FMath::Max(F.Touch, FVector::Dist(Mark(Poses[Event.Player], Part), State.Players[Event.Player].Points[Part]) * 100.);
						}
					}
				}
			}
			Was = MoveTemp(Poses);
			WasBase = MoveTemp(Bases);
		}
		return F;
	}
}

/** Recorded kicks, headers, tackles and saves in five matches: where the ball is met, where feet stand, what jumps. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FActionTest, "FootBall.Body.Action", Recordings::Flags)
bool FActionTest::RunTest(const FString&)
{
	const FMotionBank* Bank = FMotionBank::Default();
	if (!TestNotNull(TEXT("recorded moves, see tools/export_motion.gd"), Bank))
	{
		return false;
	}
	for (const FActionClip& Action : FLiveActions::Clips())
	{
		const FMotionClip* Clip = Bank->Actions.Find(Action.Name);
		TestTrue(Action.Name, Clip && Action.First < Action.Key && Action.Key < Action.Last && Action.Last * Clip->Rate < Clip->Poses.Num());
	}
	int32 Total[Kinds] = {};
	for (int32 Case = 0; Case < UE_ARRAY_COUNT(Recordings::Cases); ++Case)
	{
		TArray<FSimState> All;
		if (!TestTrue(TEXT("recorded states, see tools/record_live.py"), Recordings::States(Recordings::Cases[Case], All)))
		{
			return false;
		}
		const FFindings F = Play(All, *Bank);
		FString Note = Recordings::Cases[Case];
		for (int32 K = 1; K < Kinds; ++K)
		{
			Total[K] += F.Started[K];
			if (F.Started[K])
			{
				Note += FString::Printf(TEXT("\n  %s %d, %d pictures, changes %.1f cm a state (%s), jumps %.1f cm (%s)"),
					KindNames[K], F.Started[K], F.Shown[K], F.Change[K], *F.Worst[K], F.Jump[K], *F.JumpAt[K]);
			}
			// The boot of a hard kick covers 31 cm in the state before the top of its swing and 12 after it.
			TestTrue(FString::Printf(TEXT("%s: a %s jumps %.1f cm (%s)"), Recordings::Cases[Case], KindNames[K], F.Jump[K], *F.JumpAt[K]), F.Jump[K] < 25.);
		}
		AddInfo(Note);
		AddInfo(FString::Printf(TEXT("  %d touches within %.5f cm (%s); %d slides; standing foot off %.4f cm (%s), slips %.2f cm more than its mark, which slips %.2f (%s); legs %.2f cm longer (%s); lowest sole %.2f cm (%s); %.3f ms a state, at most %.3f; the simulator's own movement jumps %.1f cm"),
			F.Touches, F.Touch, *F.Where, F.Slides, F.Foot, *F.FootAt, F.Slip, F.OwnSlip, *F.SlipAt, F.Long, *F.LongAt, F.Sole * 100., *F.SoleAt, F.Milliseconds, F.Slowest, F.OwnJump));
		TestTrue(TEXT("the ball is met within 1 cm of the mark"), F.Touch < 1.);
		TestTrue(TEXT("the standing foot stays"), F.Foot < 2. && F.Slip < 2.);
		TestEqual(TEXT("broken poses"), F.Invalid, 0);
		TestEqual(TEXT("kicks, headers, tackles and saves without a move"), F.Unseen, 0);
		TestTrue(TEXT("boots over the grass, ") + F.SoleAt, F.Sole > -0.005);
		TestTrue(TEXT("legs stay whole"), F.Long < 3.);
		TestTrue(TEXT("fast enough for 22 players"), F.Milliseconds < 1.);
	}
	for (int32 K = 1; K < Kinds; ++K)
	{
		TestTrue(FString::Printf(TEXT("the matches show a %s"), KindNames[K]), Total[K] > 0);
	}
	return true;
}

/** Who wins the ball at a run slides for it: down in time, up again, and nobody else goes down. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FSlideTest, "FootBall.Body.Slide", Recordings::Flags)
bool FSlideTest::RunTest(const FString&)
{
	const FMotionBank* Bank = FMotionBank::Default();
	if (!TestNotNull(TEXT("recorded moves"), Bank) || !TestTrue(TEXT("the slide, see tools/export_sample_motion.ps1"), Bank->Actions.Contains(TEXT("slide tackle"))))
	{
		return false;
	}
	int32 Won = 0, Missed = 0;
	for (const TCHAR* Case : {TEXT("slides-120"), TEXT("duel-120")})
	{
		TArray<FSimState> All;
		if (!TestTrue(TEXT("recorded states, see tools/record_live.py"), Recordings::States(Case, All)))
		{
			return false;
		}
		const int32 Count = All[0].Players.Num();
		FLiveActions Actions(Bank);
		TArray<FLiveBody> Bodies;
		struct FRun
		{
			int32 Begun = INDEX_NONE;
			bool bWon = false;
			double Lowest = 1., Foot = 0., Early = 0., Up = 0.;
		};
		TArray<FRun> Runs;
		Runs.SetNum(Count);
		for (int32 I = 0; I < Count; ++I)
		{
			Bodies.Emplace(I % All[0].TeamSize ? Bank : nullptr);
		}
		for (const FSimState& State : All)
		{
			Actions.Update(State);
			for (int32 I = 0; I < Count; ++I)
			{
				const FLivePose Pose = Actions.Apply(Bodies[I].Stream(State.Players[I], State.Tick), State.Players[I], I);
				const FLiveActions::FMove& Move = Actions.Move(I);
				FRun& Run = Runs[I];
				const bool bSlides = Move.IsSlide();
				if (bSlides && Run.Begun == INDEX_NONE)
				{
					Run = FRun();
					Run.Begun = State.Tick;
				}
				if (Run.Begun == INDEX_NONE)
				{
					continue;
				}
				for (const FSimEvent& Event : State.Events)
				{
					if (Event.Kind == TEXT("tackle") && Event.Player == I)
					{
						Run.bWon = true;
						Run.Early = (Event.Tick - Run.Begun) / 120.;
						Run.Foot = FVector::Dist(Pose.Toe(FMath::Max(0, Move.Leg)), State.Ball);
					}
				}
				Run.Lowest = FMath::Min(Run.Lowest, Pose.At[0].Y);
				Run.Up = Pose.At[0].Y < 0.7 ? (State.Tick - Run.Begun) / 120. : Run.Up;
				TestTrue(TEXT("whole pose"), Pose.IsValid());
				if (!bSlides)
				{
					AddInfo(FString::Printf(TEXT("%s tick %d, player %d: %s, seen %.2f s ahead, foot %.2f m from the ball, hips down to %.2f m, up again after %.2f s, over after %.2f s"), Case, Run.Begun, I,
						Run.bWon ? TEXT("won") : TEXT("missed"), Run.Early, Run.Foot, Run.Lowest, Run.Up, (State.Tick - Run.Begun) / 120.));
					++(Run.bWon ? Won : Missed);
					// Somebody who is pushed or has to play on at once never gets down.
					const bool bCut = State.Tick - Run.Begun < 48;
					TestTrue(TEXT("on the ground, and not for long"), bCut || (Run.Lowest < 0.3 && Run.Lowest > 0.08 && Run.Up < 1.1));
					TestTrue(TEXT("the foot is at the ball"), Run.Early <= 0.1 || Run.Foot < 0.35);
					Run.Begun = INDEX_NONE;
				}
			}
		}
		const FFindings F = Play(All, *Bank);
		const int32 K = int32(EKind::Tackle);
		AddInfo(FString::Printf(TEXT("%s: jumps %.1f cm (%s), touch off %.5f cm, lowest sole %.2f cm, legs %.2f cm longer"), Case, F.Jump[K], *F.JumpAt[K], F.Touch, F.Sole * 100., F.Long));
		TestTrue(TEXT("no jumps, soles over the grass, the ball met"), F.Jump[K] < 20. && F.Sole > -0.005 && F.Touch < 1.);
	}
	AddInfo(FString::Printf(TEXT("%d slides won the ball, %d missed it"), Won, Missed));
	TestTrue(TEXT("slides win the ball, and more often than not"), Won > 1 && Won > Missed);
	return true;
}

#endif
