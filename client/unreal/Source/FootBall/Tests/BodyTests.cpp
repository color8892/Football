#include "Async/ParallelFor.h"
#include "Body/CharacterSkin.h"
#include "Body/LiveBody.h"
#include "Components/SkeletalMeshComponent.h"
#include "Engine/SkeletalMesh.h"
#include "Engine/World.h"
#include "Misc/AutomationTest.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Rendering/SkeletalMeshRenderData.h"
#include "Serialization/MemoryReader.h"
#include "Pitch/MatchView.h"
#include "Sim/Coords.h"
#include "Sim/SimState.h"
#include "Tests/Recordings.h"

#if WITH_DEV_AUTOMATION_TESTS

using Recordings::Flags;
using Recordings::Recorded;
using Recordings::States;

namespace
{
	/** Those that tools/dump_live_pose.gd has posed in Godot. */
	const TCHAR* const Cases[] = {TEXT("plain-30"), TEXT("aerial-120"), TEXT("wing-20")};

	/** What tools/dump_live_pose.gd wrote: the header and a reader behind it. */
	struct FDump
	{
		TArray<uint8> Raw;
		TUniquePtr<FMemoryReader> Reader;
		uint32 Count = 0, Players = 0, Bones = 0;

		bool Open(const FString& File, const char* Magic)
		{
			if (!FFileHelper::LoadFileToArray(Raw, *File) || Raw.Num() < 21 || FMemory::Memcmp(Raw.GetData(), Magic, 9) != 0)
			{
				return false;
			}
			Reader = MakeUnique<FMemoryReader>(Raw);
			Reader->Seek(9);
			*Reader << Count << Players << Bones;
			return true;
		}
	};

	/** The strides that Godot has too, without those of the engine. */
	const FMotionBank* Godots()
	{
		static FMotionBank Bank;
		static const bool bLoaded = FMotionBank::Load(FMotionBank::DefaultFile(), Bank);
		return bLoaded ? &Bank : nullptr;
	}

	double Degrees(const FQuat& A, const FQuat& B)
	{
		return FMath::RadiansToDegrees(A.GetNormalized().AngularDistance(B.GetNormalized()));
	}

	/** The head is nearer to the chest than the neck is long. Godot turns the chest over then; here it stays. */
	bool IsTucked(const FSimPlayer& Player)
	{
		return Player.Joints.IsEmpty() && FVector::Dist(Player.Points[0], Player.Points[1]) < 0.181;
	}

	/** A direction across a bone that stands along Way. */
	FVector Aside(const FVector& Way)
	{
		return Way.IsZero() ? FVector(0., 0., 1.) : FVector::CrossProduct(Way, FMath::Abs(Way.Y) < 0.9 ? FVector(0., 1., 0.) : FVector(1., 0., 0.)).GetSafeNormal();
	}

	struct FWorst
	{
		double Value = 0;
		FString Where;
		void Add(double New, int32 Tick, int32 Player, int32 Bone)
		{
			if (New > Value || !FMath::IsFinite(New))
			{
				Value = New;
				Where = FString::Printf(TEXT("tick %d, player %d, part %d"), Tick, Player, Bone);
			}
		}
	};
}

/** Every joint of every player in 5103 states, next to what Godot made of them. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FPoseTest, "FootBall.Body.Pose", Flags)
bool FPoseTest::RunTest(const FString&)
{
	const FMotionBank* Bank = Godots();
	if (!TestNotNull(TEXT("recorded strides, see tools/export_motion.gd"), Bank))
	{
		return false;
	}
	TArray<FString> Problems, Notes;
	Problems.SetNum(UE_ARRAY_COUNT(Cases));
	Notes.SetNum(UE_ARRAY_COUNT(Cases));
	ParallelFor(Problems.Num(), [&](int32 Case)
	{
		TArray<FSimState> All;
		FDump Dump;
		if (!States(Cases[Case], All) || !Dump.Open(Recorded(TEXT("pose-"), Cases[Case], TEXT(".bin")), "LIVEPOSE1")
			|| Dump.Count != All.Num() || Dump.Bones != FLivePose::Count)
		{
			Problems[Case] = TEXT("run tools/record_live.py and tools/dump_live_pose.gd first");
			return;
		}
		TArray<FLiveBody> Bodies;
		for (uint32 I = 0; I < Dump.Players; ++I)
		{
			Bodies.Emplace(I % All[0].TeamSize ? Bank : nullptr);
		}
		FWorst Joint, Turn, Toe, Head;
		double Sole = 1.;
		int32 Invalid = 0, Poses = 0, Moving = 0;
		for (const FSimState& State : All)
		{
			uint32 Tick = 0;
			*Dump.Reader << Tick;
			for (uint32 I = 0; I < Dump.Players; ++I)
			{
				const FSimPlayer& Player = State.Players[I];
				uint8 Visible = 0;
				*Dump.Reader << Visible;
				const FLivePose* Pose = Visible ? &Bodies[I].Stream(Player, State.Tick) : nullptr;
				for (int32 B = 0; B < FLivePose::Count; ++B)
				{
					FVector3f At;
					FQuat4f Q;
					*Dump.Reader << At << Q.X << Q.Y << Q.Z << Q.W;
					if (Pose)
					{
						Joint.Add(FVector::Dist(Pose->At[B], FVector(At)) * 100., Tick, I, B);
						if (B != 1 || !IsTucked(Player))
						{
							Turn.Add(Degrees(Pose->Axes[B].ToQuat(), FQuat(Q)), Tick, I, B);
						}
					}
				}
				if (!Pose)
				{
					continue;
				}
				++Poses;
				Moving += Bodies[I].Stride() && Bodies[I].Stride()->Weight > 0.;
				Invalid += !Pose->IsValid();
				Head.Add(FVector::Dist(Pose->At[3], Player.Points[0]) * 100., Tick, I, 3);
				for (int32 J = 0; J < 2; ++J)
				{
					Toe.Add(FVector::Dist(Pose->Toe(J), Player.Points[3 + J]) * 100., Tick, I, 12 + 3 * J);
					Sole = FMath::Min(Sole, Pose->Sole(J));
				}
			}
		}
		Notes[Case] = FString::Printf(TEXT("%s: %d poses, %d with a stride; joints %.4f cm (%s), turned %.3f deg (%s), toes %.5f cm, head %.5f cm, lowest sole %.2f cm"),
			Cases[Case], Poses, Moving, Joint.Value, *Joint.Where, Turn.Value, *Turn.Where, Toe.Value, Head.Value, Sole * 100.);
		if (!(Joint.Value < 0.5) || !(Turn.Value < 1.) || !(Toe.Value < 0.5) || !(Head.Value < 0.5)
			|| !(Sole > -0.005) || Invalid || !Moving || !Dump.Reader->AtEnd())
		{
			Problems[Case] = FString::Printf(TEXT("%d invalid, %s"), Invalid, *Notes[Case]);
		}
	});
	for (int32 I = 0; I < Problems.Num(); ++I)
	{
		AddInfo(Notes[I]);
		TestEqual(Cases[I], Problems[I], FString());
	}
	return true;
}

/** What the other libraries of strides add to the recordings: how often they are used, and whether limbs stay as calm. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FEngineMotionTest, "FootBall.Body.EngineMotion", Flags)
bool FEngineMotionTest::RunTest(const FString&)
{
	struct FTry
	{
		const TCHAR* Name;
		FMotionBank Bank;
		double Step = 0, Mean = 0, Miss = 0, Seconds = 0;
		int32 Poses = 0, Apart = 0;
		TMap<FString, int32> Used;
	};
	TArray<FTry> Tries;
	Tries.Add({TEXT("recordings")});
	if (!TestNotNull(TEXT("recorded strides, see tools/export_motion.gd"), Godots()))
	{
		return false;
	}
	Tries[0].Bank = *Godots();
	Tries.Add({TEXT("and the engine"), Tries[0].Bank});
	if (!TestEqual(TEXT("strides of the engine, see tools/export_engine_motion.ps1"), Tries[1].Bank.Add(FMotionBank::EngineFile()), 16))
	{
		return false;
	}
	// This one needs an account with Epic.
	FTry Sample{TEXT("or the sample"), Tries[0].Bank};
	if (Sample.Bank.Add(FMotionBank::SampleFile()) > 0)
	{
		Tries.Add(Sample);
	}
	else
	{
		AddInfo(TEXT("without the sample, see tools/export_sample_motion.ps1"));
	}
	for (int32 T = 1; T < Tries.Num(); ++T)
	{
		for (const FMotionClip& Clip : Tries[T].Bank.Clips)
		{
			// Ahead is ahead and left is left.
			const bool bEngine = Clip.Name.StartsWith(TEXT("MF_")), bSample = Clip.Name.StartsWith(TEXT("M_Neutral_"));
			const bool bLeft = bEngine ? Clip.Name.EndsWith(TEXT("_Left")) : Clip.Name.EndsWith(TEXT("_Loop_LL")) || Clip.Name.EndsWith(TEXT("_Loop_LR"));
			const bool bRight = bEngine ? Clip.Name.EndsWith(TEXT("_Right")) : Clip.Name.EndsWith(TEXT("_Loop_RL")) || Clip.Name.EndsWith(TEXT("_Loop_RR"));
			if (bEngine || (bSample && (bLeft || bRight || Clip.Name.EndsWith(TEXT("_Loop_F")))))
			{
				TestTrue(Clip.Name + TEXT(" goes its way"), bLeft ? Clip.Direction.X > 0.5f : bRight ? Clip.Direction.X < -0.5f : FMath::Abs(Clip.Direction.Z) > 0.9f);
			}
			if (bEngine || bSample)
			{
				float Lowest = 1.f;
				for (const TArray<FVector3f>& Pose : Clip.Poses)
				{
					Lowest = FMath::Min3(Lowest, Pose[14].Y, Pose[18].Y);
				}
				TestTrue(Clip.Name + TEXT(" stands on the grass"), FMath::Abs(Lowest) < 0.06f && Clip.Poses[0][0].Y > 0.7f);
			}
		}
	}
	TArray<FSimState> All;
	if (!TestTrue(TEXT("recorded states"), States(TEXT("aerial-120"), All)))
	{
		return false;
	}
	for (FTry& Try : Tries)
	{
		const double Begun = FPlatformTime::Seconds();
		for (int32 I = 1; I < All[0].TeamSize; ++I)
		{
			FLiveBody Body(&Try.Bank);
			FLivePose Last;
			for (const FSimState& State : All)
			{
				const FLivePose& Pose = Body.Stream(State.Players[I], State.Tick);
				if (!TestTrue(TEXT("whole pose"), Pose.IsValid()))
				{
					return false;
				}
				if (Body.Stride() && Body.Stride()->Weight > 0. && Body.Stride()->Clip)
				{
					++Try.Poses;
					Try.Miss += Body.Stride()->Miss;
					Try.Apart += Body.Stride()->Miss > 0.5;
					++Try.Used.FindOrAdd(Body.Stride()->Clip->Name);
					for (const int32 B : {6, 9})
					{
						const double Moved = FVector::Dist(Pose.At[B] - Pose.At[1], Last.At[B] - Last.At[1]) * 100.;
						Try.Mean += Moved;
						Try.Step = State.Tick > All[0].Tick ? FMath::Max(Try.Step, Moved) : 0.;
					}
				}
				Last = Pose;
			}
		}
		Try.Seconds = FPlatformTime::Seconds() - Begun;
	}
	for (FTry& Try : Tries)
	{
		const double Share = 100. / FMath::Max(1, Try.Poses);
		AddInfo(FString::Printf(TEXT("%s: feet off by %.4f, by more than 0.5 in %.1f %%; a hand moves %.2f cm a state, at most %.1f; %.4f ms for a player and state"),
			Try.Name, Try.Miss / Try.Poses, Share * Try.Apart, Try.Mean / (2. * Try.Poses), Try.Step, 1000. * Try.Seconds / (All.Num() * (All[0].TeamSize - 1))));
		TestTrue(FString(Try.Name) + TEXT(": hands as calm as before"), Try.Step < FMath::Max(20., Tries[0].Step * 1.2));
	}
	FTry& Full = Tries.Last();
	Full.Used.ValueSort(TGreater<int32>());
	FString Note;
	int32 Listed = 0;
	for (const TPair<FString, int32>& Item : Full.Used)
	{
		Note += Listed++ < 25 ? FString::Printf(TEXT("\n  %s %.1f %%"), *Item.Key, 100. * Item.Value / Full.Poses) : FString();
	}
	TestTrue(TEXT("the sample fits the feet best"), Tries.Num() < 3 || Tries[2].Miss / Tries[2].Poses < Tries[0].Miss / Tries[0].Poses);
	AddInfo(FString::Printf(TEXT("%d of %d strides used%s"), Full.Used.Num(), Full.Bank.Clips.Num(), *Note));
	return true;
}

/** The cases of tools/check_live_motion.gd. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FMotionTest, "FootBall.Body.Motion", Flags)
bool FMotionTest::RunTest(const FString&)
{
	const FMotionBank* Bank = Godots();
	TArray<FSimState> All;
	if (!TestNotNull(TEXT("recorded strides, see tools/export_motion.gd"), Bank)
		|| !TestTrue(TEXT("recorded states"), States(TEXT("aerial-120"), All)))
	{
		return false;
	}
	TestEqual(TEXT("clips"), Bank->Clips.Num(), 10);
	for (const FMotionClip& Clip : Bank->Clips)
	{
		int32 Left = 0, Right = 0;
		for (int32 K = 0; K < Clip.Feet.Num(); K += 2)
		{
			Left = Clip.Feet[K].X > Clip.Feet[Left].X ? K : Left;
			Right = Clip.Feet[K].X < Clip.Feet[Right].X ? K : Right;
		}
		TestTrue(Clip.Name + TEXT(" alternates the feet"), Clip.Feet[Left].X - Clip.Feet[Right].X > 0.12);
		for (const int32 K : {Left, Right})
		{
			FLiveMotion Motion(*Bank);
			Motion.Choose(Clip.Speed, Clip.Direction, Clip.Feet[K]);
			TestTrue(Clip.Name + TEXT(" finds itself"), Motion.Clip == &Clip && Clip.Feet[int32(Motion.Cursor)].Equals(Clip.Feet[K], 1e-5f));
			Motion.Pose = Clip.Poses[K];
			const double Before = Motion.Cursor;
			Motion.Choose(Clip.Speed, Clip.Direction, Clip.Feet[K] + FVector3f(0.001f));
			TestTrue(Clip.Name + TEXT(" stays"), Motion.Clip == &Clip && Motion.Cursor == Before);
		}
	}

	// Falling, jumping ticks and jumps in place or time drop the stride at once.
	FSimPlayer Runner = All[0].Players[1];
	Runner.Phase = TEXT("run");
	Runner.Balance = 1.;
	Runner.Drive.Reset();
	const FVector Face(0., 0., 1.), Hip(0., 0.93, 0.);
	FLiveMotion Motion(*Bank);
	for (int32 Cycle = 0; Cycle < 5; ++Cycle)
	{
		const int32 First = Cycle * 80;
		for (int32 F = 0; F < 12; ++F)
		{
			Motion.Update(Runner, Hip + Face * F * 0.11, Face, First + F * 4);
		}
		TestTrue(TEXT("runs"), Motion.Weight > 0. && Motion.Clip);
		FSimPlayer Next = Runner;
		Next.Drive = Cycle == 0 ? TEXT("air") : Cycle == 4 ? TEXT("fall") : TEXT("");
		Next.Balance = Cycle == 1 ? 0.35 : 1.;
		Motion.Update(Next, Hip + Face * (Cycle == 3 ? 16. : 1.32), Face, Cycle == 2 ? First - 4 : First + 48);
		TestTrue(FString::Printf(TEXT("drops the stride %d"), Cycle), Motion.Weight == 0. && !Motion.Clip && Motion.Pose.IsEmpty());
	}

	// A stride may bend arms and knees, nothing else.
	TArray<FLiveBody> Live;
	for (int32 I = 0; I < All[0].Players.Num(); ++I)
	{
		Live.Emplace(I % All[0].TeamSize ? Bank : nullptr);
	}
	double Moved = 0, Arm = 0, Knee = 0;
	int32 Wrong = 0;
	const TSet<FString> Acts = {TEXT("air"), TEXT("step"), TEXT("fall"), TEXT("rise"), TEXT("brace")};
	for (const FSimState& State : All)
	{
		for (int32 I = 0; I < Live.Num(); ++I)
		{
			const FLivePose& A = Live[I].Stream(State.Players[I], State.Tick);
			FLiveBody Plain;
			const FLivePose& B = Plain.Stream(State.Players[I], State.Tick);
			const bool bStride = Live[I].Stride() && Live[I].Stride()->Weight > 0.;
			Wrong += bStride && (State.Players[I].Balance < 0.72 || Acts.Contains(State.Players[I].Drive));
			for (int32 K = 0; K < FLivePose::Count; ++K)
			{
				const double Gap = FVector::Dist(A.At[K], B.At[K]);
				double& Worst = K == 11 || K == 14 ? Knee : K >= 5 && K <= 9 && K != 7 ? Arm : Moved;
				Worst = FMath::Max(Worst, Gap);
				Wrong += !bStride && Gap > 0.;
			}
		}
	}
	TestTrue(FString::Printf(TEXT("arms %.3f m and knees %.3f m follow the recording"), Arm, Knee), Arm > 0.02 && Knee > 0.001);
	TestTrue(FString::Printf(TEXT("the rest stays, %g m"), Moved), Moved < 1e-6);
	TestEqual(TEXT("strides where the body acts on its own"), Wrong, 0);
	return true;
}

/** -Smooth between two states: the ends are the states, the middle keeps limbs whole, jumps stay jumps. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FSmoothTest, "FootBall.Body.Smooth", Flags)
bool FSmoothTest::RunTest(const FString&)
{
	TArray<FSimState> All;
	if (!TestTrue(TEXT("recorded states"), States(TEXT("aerial-120"), All)))
	{
		return false;
	}
	TArray<FLiveBody> Bodies;
	for (int32 I = 0; I < All[0].Players.Num(); ++I)
	{
		Bodies.Emplace(I % All[0].TeamSize ? Godots() : nullptr);
	}
	FMatchPicture Before;
	double Ends = 0, Shorter = 0;
	int32 Invalid = 0, Jumps = 0;
	for (const FSimState& State : All)
	{
		FMatchPicture Now;
		Now.Tick = State.Tick;
		Now.Ball = State.Ball;
		Now.BallTurn = State.BallRotation;
		for (int32 I = 0; I < Bodies.Num(); ++I)
		{
			Now.OnPitch.Add(true);
			Now.Poses.Add(Bodies[I].Stream(State.Players[I], State.Tick));
		}
		if (Before.Tick != INDEX_NONE)
		{
			const FMatchPicture First = FMatchPicture::Between(Before, Now, 0.);
			const FMatchPicture Half = FMatchPicture::Between(Before, Now, 0.5);
			const FMatchPicture Full = FMatchPicture::Between(Before, Now, 1.);
			for (int32 I = 0; I < Bodies.Num(); ++I)
			{
				Invalid += !Half.Poses[I].IsValid();
				const FLivePose& A = Before.Poses[I];
				const FLivePose& B = Now.Poses[I];
				const bool bJump = FVector::Dist(A.At[0], B.At[0]) > 1.;
				Jumps += bJump;
				for (int32 J = 0; J < FLivePose::Count; ++J)
				{
					Ends = FMath::Max3(Ends, FVector::Dist(Full.Poses[I].At[J], B.At[J]), FVector::Dist(First.Poses[I].At[J], (bJump ? B : A).At[J]));
				}
				// A shin keeps its length unless it turns fast.
				for (const int32 J : {11, 14})
				{
					const double Length = FMath::Min(FVector::Dist(A.At[J], A.At[J + 1]), FVector::Dist(B.At[J], B.At[J + 1]));
					Shorter = FMath::Max(Shorter, Length - FVector::Dist(Half.Poses[I].At[J], Half.Poses[I].At[J + 1]));
				}
			}
		}
		Before = MoveTemp(Now);
	}
	TestTrue(FString::Printf(TEXT("starts and ends on the states, off by %g m"), Ends), Ends < 1e-9);
	TestEqual(TEXT("broken poses"), Invalid, 0);
	TestTrue(FString::Printf(TEXT("%d jumps in the match"), Jumps), Jumps > 0);
	AddInfo(FString::Printf(TEXT("a shin is at most %.1f cm shorter half way"), Shorter * 100.));
	TestTrue(TEXT("shins stay whole"), Shorter < 0.05);
	return true;
}

/** The character model on the same states: every bone next to Godot's, then the engine's own result. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FSkinTest, "FootBall.Body.Skin", Flags)
bool FSkinTest::RunTest(const FString&)
{
	// The model that Godot has too.
	USkeletalMesh* Model = ACharacterSkin::Model(ACharacterSkin::EModel::Old);
	const FMotionBank* Bank = Godots();
	if (!TestNotNull(TEXT("character model, see tools/import_player.ps1"), Model) || !TestNotNull(TEXT("strides"), Bank))
	{
		return false;
	}
	const FSkeletalMeshLODRenderData& Lod = Model->GetResourceForRendering()->LODRenderData[0];
	TMap<FName, FBox> Parts;
	for (const FSkelMeshRenderSection& Section : Lod.RenderSections)
	{
		FBox& Box = Parts.Add(Model->GetMaterials()[Section.MaterialIndex].MaterialSlotName, FBox(ForceInit));
		for (uint32 V = 0; V < Section.NumVertices; ++V)
		{
			Box += FVector(Lod.StaticVertexBuffers.PositionVertexBuffer.VertexPosition(Section.BaseVertexIndex + V));
		}
	}
	// The import names the pieces by their order in the file. Heights tell whether that still holds.
	const TTuple<const TCHAR*, double, double> Heights[] = {{TEXT("Shoes"), -1., 15.}, {TEXT("Socks"), 2., 42.},
		{TEXT("Shorts"), 50., 100.}, {TEXT("Shirt"), 85., 157.}, {TEXT("Hair"), 150., 182.}, {TEXT("Body"), 20., 180.}};
	for (const auto& [Name, Low, High] : Heights)
	{
		const FBox* Box = Parts.Find(Name);
		TestTrue(FString::Printf(TEXT("%s where it belongs"), Name), Box && Box->Min.Z > Low && Box->Max.Z < High);
	}
	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	ACharacterSkin* Skin = World->SpawnActor<ACharacterSkin>();
	Skin->Dress(*Model, true, false, 1);
	const FSkinMap& Map = Skin->Bones();
	FSkinMap AsGodot = Map;
	AsGodot.Ankle = 0.03;
	for (const TCHAR* Case : {TEXT("aerial-120"), TEXT("wing-20")})
	{
		TArray<FSimState> All;
		FDump Dump;
		if (!TestTrue(TEXT("recorded states"), States(Case, All))
			|| !TestTrue(TEXT("tools/dump_live_pose.gd --skin"), Dump.Open(Recorded(TEXT("skin-"), Case, TEXT(".bin")), "LIVESKIN1")))
		{
			break;
		}
		TArray<FLiveBody> Bodies;
		for (uint32 I = 0; I < Dump.Players; ++I)
		{
			Bodies.Emplace(I % All[0].TeamSize ? Bank : nullptr);
		}
		FWorst Joint, Turn, Engine, Stretch;
		TArray<double> Lowest;
		for (int32 N = 0; N < All.Num(); ++N)
		{
			const bool bCompare = N % 6 == 0;
			uint32 Tick = 0;
			if (bCompare)
			{
				*Dump.Reader << Tick;
			}
			for (uint32 I = 0; I < Dump.Players; ++I)
			{
				uint8 Visible = FMath::Abs(All[N].Players[I].Points[2].X) < All[N].HalfWidth + 6.;
				if (bCompare)
				{
					*Dump.Reader << Visible;
				}
				const FLivePose* Pose = Visible ? &Bodies[I].Stream(All[N].Players[I], All[N].Tick) : nullptr;
				if (!bCompare)
				{
					continue;
				}
				FSkinBone Bones[FSkinMap::Count];
				if (Pose)
				{
					AsGodot.Solve(*Pose, Bones);
				}
				for (int32 B = 0; B < FSkinMap::Count; ++B)
				{
					FVector3f V[4];
					*Dump.Reader << V[0] << V[1] << V[2] << V[3];
					if (Pose && !IsTucked(All[N].Players[I]))
					{
						Joint.Add(FVector::Dist(Bones[B].At, FVector(V[0])) * 100., Tick, I, B);
						// Where the far end and the front of the bone come to lie.
						const FVector Long = Map.Span(B).GetSafeNormal();
						for (const FVector& Way : {Long.IsZero() ? FVector(0., 1., 0.) : Long, Aside(Long)})
						{
							const FVector Theirs = FVector(V[1]) * Way.X + FVector(V[2]) * Way.Y + FVector(V[3]) * Way.Z;
							Turn.Add(FMath::RadiansToDegrees(FMath::Acos(FMath::Clamp(FVector::DotProduct(
								Bones[B].Turn.RotateVector(Way), Theirs.GetSafeNormal()), -1., 1.))), Tick, I, B);
						}
					}
				}
				// The engine's own bones for some of them.
				if (Pose && (N / 6 + I) % 11 == 0)
				{
					Skin->Show(*Pose);
					Map.Solve(*Pose, Bones);
					for (int32 B = 0; B < FSkinMap::Count; ++B)
					{
						const FTransform Bone = Skin->Mesh().GetBoneTransform(Map.Index(B));
						Engine.Add(FVector::Dist(Bone.GetLocation(), FootBallCoords::Position(Bones[B].At)), Tick, I, B);
						Stretch.Add(FMath::Abs(Bone.GetScale3D().GetMax() / Bone.GetScale3D().GetMin() - FMath::Max(Bones[B].Stretch, 1. / Bones[B].Stretch)), Tick, I, B);
					}
					// The boots as they are drawn, for players on their feet.
					if (Pose->At[0].Y > 0.8)
					{
						TArray<FMatrix44f> Matrices;
						TArray<FVector3f> Points;
						Skin->Mesh().CacheRefToLocalMatrices(Matrices);
						USkinnedMeshComponent::ComputeSkinnedPositions(&Skin->Mesh(), Points, Matrices, Lod, *Skin->Mesh().GetSkinWeightBuffer(0));
						double Low = 1000.;
						for (const FSkelMeshRenderSection& Section : Lod.RenderSections)
						{
							for (uint32 V = 0; V < Section.NumVertices; ++V)
							{
								Low = FMath::Min(Low, double(Points[Section.BaseVertexIndex + V].Z));
							}
						}
						Lowest.Add(Low);
					}
				}
			}
		}
		Lowest.Sort();
		AddInfo(FString::Printf(TEXT("%s: lowest point of the drawn player over the grass, %d pictures: least %.2f, 5%% below %.2f, half below %.2f cm"),
			Case, Lowest.Num(), Lowest[0], Lowest[Lowest.Num() / 20], Lowest[Lowest.Num() / 2]));
		TestTrue(TEXT("soles on the grass"), Lowest[0] > -0.6 && Lowest[Lowest.Num() / 2] < 0.5);
		const FString Note = FString::Printf(TEXT("%s: bones %.4f cm (%s), turned %.2f deg (%s), engine %.4f cm (%s), stretch off by %.5f"),
			Case, Joint.Value, *Joint.Where, Turn.Value, *Turn.Where, Engine.Value, *Engine.Where, Stretch.Value);
		AddInfo(Note);
		TestTrue(Note, Joint.Value < 0.5 && Turn.Value < 2. && Engine.Value < 0.5 && Stretch.Value < 0.001 && Dump.Reader->AtEnd());
	}
	World->DestroyWorld(false);
	return true;
}

namespace
{
	/** A model made for the client: complete, light enough for 22 of it, and on every pose without twisted limbs. */
	void Wear(FAutomationTestBase& Test, USkeletalMesh* Model, const FMotionBank* Bank, TConstArrayView<TTuple<const TCHAR*, double, double>> Heights)
	{
		const TIndirectArray<FSkeletalMeshLODRenderData>& Lods = Model->GetResourceForRendering()->LODRenderData;
		Test.TestEqual(TEXT("versions for the distance"), Lods.Num(), 4);
		Test.TestTrue(TEXT("few points near and far"), Lods[0].GetNumVertices() < 20000 && Lods.Last().GetNumVertices() < 2000);
		const FSkeletalMeshLODRenderData& Lod = Lods[0];
		TMap<FName, FBox> Parts;
		for (const FSkelMeshRenderSection& Section : Lod.RenderSections)
		{
			FBox& Box = Parts.Add(Model->GetMaterials()[Section.MaterialIndex].MaterialSlotName, FBox(ForceInit));
			for (uint32 V = 0; V < Section.NumVertices; ++V)
			{
				Box += FVector(Lod.StaticVertexBuffers.PositionVertexBuffer.VertexPosition(Section.BaseVertexIndex + V));
			}
		}
		Test.TestEqual(TEXT("parts"), Parts.Num(), Heights.Num());
		for (const auto& [Name, Low, High] : Heights)
		{
			const FBox* Box = Parts.Find(Name);
			Test.TestTrue(FString::Printf(TEXT("%s where it belongs: %s"), Name, Box ? *Box->ToString() : TEXT("none")), Box && Box->Min.Z > Low && Box->Max.Z < High);
		}
		UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
		ACharacterSkin* Skin = World->SpawnActor<ACharacterSkin>();
		Skin->Dress(*Model, true, false, 1);
		const FSkinMap& Map = Skin->Bones();
		for (const TCHAR* Case : {TEXT("aerial-120"), TEXT("wing-20")})
		{
			TArray<FSimState> All;
			if (!Test.TestTrue(TEXT("recorded states"), States(Case, All)))
			{
				break;
			}
			TArray<FLiveBody> Bodies;
			for (int32 I = 0; I < All[0].Players.Num(); ++I)
			{
				Bodies.Emplace(I % All[0].TeamSize ? Bank : nullptr);
			}
			FWorst Engine, Twist;
			TArray<double> Lowest, Twists;
			for (int32 N = 0; N < All.Num(); ++N)
			{
				for (int32 I = 0; I < All[N].Players.Num(); ++I)
				{
					const FLivePose& Pose = Bodies[I].Stream(All[N].Players[I], All[N].Tick);
					if ((N + I * 7) % 66)
					{
						continue;
					}
					const int32 Tick = All[N].Tick;
					FSkinBone Bones[FSkinMap::Count];
					Map.Solve(Pose, Bones);
					Skin->Show(Pose);
					for (int32 B = 0; B < FSkinMap::Count; ++B)
					{
						Engine.Add(FVector::Dist(Skin->Mesh().GetBoneTransform(Map.Index(B)).GetLocation(), FootBallCoords::Position(Bones[B].At)), Tick, I, B);
					}
					// How far upper arm and thigh turn about themselves against what they hang on.
					for (const TPair<int32, int32>& Joint : {TPair<int32, int32>(3, 7), TPair<int32, int32>(3, 11), TPair<int32, int32>(0, 14), TPair<int32, int32>(0, 18)})
					{
						const FQuat Turn = Bones[Joint.Key].Turn.Inverse() * Bones[Joint.Value].Turn;
						FQuat Swing, Own;
						Turn.ToSwingTwist(Map.Span(Joint.Value).GetSafeNormal(), Swing, Own);
						const double Angle = FMath::RadiansToDegrees(FMath::Abs(FMath::UnwindRadians(Own.GetAngle())));
						Twist.Add(Angle, Tick, I, Joint.Value);
						Twists.Add(Angle);
					}
					if (Pose.At[0].Y > 0.8)
					{
						TArray<FMatrix44f> Matrices;
						TArray<FVector3f> Points;
						Skin->Mesh().CacheRefToLocalMatrices(Matrices);
						USkinnedMeshComponent::ComputeSkinnedPositions(&Skin->Mesh(), Points, Matrices, Lod, *Skin->Mesh().GetSkinWeightBuffer(0));
						double Low = 1000.;
						for (const FVector3f& Point : Points)
						{
							Low = FMath::Min(Low, double(Point.Z));
						}
						Lowest.Add(Low);
					}
				}
			}
			Lowest.Sort();
			Twists.Sort();
			Test.AddInfo(FString::Printf(TEXT("%s: %d pictures, soles least %.2f, half below %.2f cm; engine %.4f cm (%s); twist half below %.0f, 95%% below %.0f, most %.0f deg (%s)"),
				Case, Lowest.Num(), Lowest[0], Lowest[Lowest.Num() / 2], Engine.Value, *Engine.Where, Twists[Twists.Num() / 2], Twists[Twists.Num() * 19 / 20], Twist.Value, *Twist.Where));
			Test.TestTrue(TEXT("bones where the pose has them"), Engine.Value < 0.5);
			Test.TestTrue(TEXT("soles on the grass"), Lowest[0] > -1. && Lowest[Lowest.Num() / 2] < 0.6);
			Test.TestTrue(TEXT("limbs are not wrung"), Twists[Twists.Num() * 19 / 20] < 100.);
		}
		World->DestroyWorld(false);
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FKellanTest, "FootBall.Body.Kellan", Flags)
bool FKellanTest::RunTest(const FString&)
{
	USkeletalMesh* Model = ACharacterSkin::Model(ACharacterSkin::EModel::Kellan);
	const FMotionBank* Bank = FMotionBank::Default();
	if (!TestNotNull(TEXT("character model, see tools/import_kellan.ps1"), Model) || !TestNotNull(TEXT("strides"), Bank)
		|| !TestEqual(TEXT("Kellan can be had"), Model->GetName(), FString(TEXT("Kellan"))))
	{
		return false;
	}
	const TTuple<const TCHAR*, double, double> Heights[] = {{TEXT("Shoes"), -0.5, 16.}, {TEXT("Socks"), 2., 50.}, {TEXT("Shorts"), 48., 100.},
		{TEXT("Shirt"), 80., 157.}, {TEXT("Head"), 130., 182.}, {TEXT("Eyes"), 160., 172.}, {TEXT("Skin"), 40., 150.}};
	Wear(*this, Model, Bank, Heights);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FMannequinTest, "FootBall.Body.Mannequin", Flags)
bool FMannequinTest::RunTest(const FString&)
{
	USkeletalMesh* Model = ACharacterSkin::Model();
	const FMotionBank* Bank = FMotionBank::Default();
	if (!TestNotNull(TEXT("character model, see tools/import_mannequin.ps1"), Model) || !TestNotNull(TEXT("strides"), Bank)
		|| !TestEqual(TEXT("the mannequin comes first"), Model->GetName(), FString(TEXT("Mannequin"))))
	{
		return false;
	}
	const TTuple<const TCHAR*, double, double> Heights[] = {{TEXT("Mannequin"), -0.5, 180.}};
	Wear(*this, Model, Bank, Heights);
	return true;
}

#endif
