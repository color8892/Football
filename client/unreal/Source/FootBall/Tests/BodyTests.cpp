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

#if WITH_DEV_AUTOMATION_TESTS

namespace
{
	constexpr EAutomationTestFlags Flags =
		EAutomationTestFlags::EditorContext | EAutomationTestFlags::ClientContext | EAutomationTestFlags::EngineFilter;
	const TCHAR* const Cases[] = {TEXT("plain-30"), TEXT("aerial-120"), TEXT("wing-20")};

	FString Recorded(const TCHAR* Kind, const TCHAR* Case, const TCHAR* End)
	{
		return FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / TEXT("../../target/ue")) / Kind + Case + End;
	}

	bool States(const TCHAR* Case, TArray<FSimState>& Out)
	{
		TArray<uint8> Raw;
		if (!FFileHelper::LoadFileToArray(Raw, *Recorded(TEXT("live-"), Case, TEXT(".out.jsonl"))))
		{
			return false;
		}
		TArray<TConstArrayView<uint8>> Lines;
		for (int32 From = 0, I = 0; I < Raw.Num(); ++I)
		{
			if (Raw[I] == '\n')
			{
				Lines.Emplace(Raw.GetData() + From, I - From);
				From = I + 1;
			}
		}
		Out.SetNum(Lines.Num());
		TAtomic<bool> bGood(true);
		ParallelFor(Lines.Num(), [&](int32 I)
		{
			FString Error;
			if (!FSimState::Parse(Lines[I], Out[I], Error))
			{
				bGood = false;
			}
		});
		return bGood && !Out.IsEmpty();
	}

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

	double Degrees(const FQuat& A, const FQuat& B)
	{
		return FMath::RadiansToDegrees(A.GetNormalized().AngularDistance(B.GetNormalized()));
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
	const FMotionBank* Bank = FMotionBank::Default();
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
						Turn.Add(Degrees(Pose->Axes[B].ToQuat(), FQuat(Q)), Tick, I, B);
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

/** The cases of tools/check_live_motion.gd. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FMotionTest, "FootBall.Body.Motion", Flags)
bool FMotionTest::RunTest(const FString&)
{
	const FMotionBank* Bank = FMotionBank::Default();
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
		Bodies.Emplace(I % All[0].TeamSize ? FMotionBank::Default() : nullptr);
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
	USkeletalMesh* Model = ACharacterSkin::Model();
	const FMotionBank* Bank = FMotionBank::Default();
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
					if (Pose)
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
		TestTrue(TEXT("soles on the grass"), Lowest[0] > -0.5 && Lowest[Lowest.Num() / 2] < 0.5);
		const FString Note = FString::Printf(TEXT("%s: bones %.4f cm (%s), turned %.2f deg (%s), engine %.4f cm (%s), stretch off by %.5f"),
			Case, Joint.Value, *Joint.Where, Turn.Value, *Turn.Where, Engine.Value, *Engine.Where, Stretch.Value);
		AddInfo(Note);
		TestTrue(Note, Joint.Value < 0.5 && Turn.Value < 2. && Engine.Value < 0.5 && Stretch.Value < 0.001 && Dump.Reader->AtEnd());
	}
	World->DestroyWorld(false);
	return true;
}

#endif
