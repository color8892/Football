#include "Body/LiveMotion.h"

#include "Misc/CommandLine.h"
#include "Misc/FileHelper.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"
#include "Serialization/MemoryReader.h"
#include "Sim/SimState.h"

namespace
{
	constexpr int32 JointCount = 19;
	const TCHAR* const Names[] = {TEXT("walk"), TEXT("jog forward"), TEXT("run"), TEXT("jog forward diagonal (2)"),
		TEXT("jog strafe left"), TEXT("jog backward diagonal (2)"), TEXT("jog backward"),
		TEXT("jog backward diagonal"), TEXT("jog strafe right"), TEXT("jog forward diagonal")};
	const TCHAR* const EnginePrefix = TEXT("MF_Unarmed_");
	const TCHAR* const SamplePrefix = TEXT("M_Neutral_");
	/** Samples in 0.2 s. What is played once is not begun with less to go. */
	constexpr int32 Soon = 12;
	const TCHAR* const Inactive[] = {TEXT("rise"), TEXT("descend"), TEXT("land"), TEXT("down"), TEXT("dive_header"),
		TEXT("halt"), TEXT("set"), TEXT("restart"), TEXT("keeper")};
	const TCHAR* const Physical[] = {TEXT("air"), TEXT("step"), TEXT("fall"), TEXT("rise"), TEXT("brace")};

	template <int32 N>
	bool Contains(const TCHAR* const (&List)[N], const FString& Name)
	{
		for (const TCHAR* Item : List)
		{
			if (Name == Item)
			{
				return true;
			}
		}
		return false;
	}

	double Wrap(double Value, double Length)
	{
		const double Rest = FMath::Fmod(Value, Length);
		return Rest < 0. ? Rest + Length : Rest;
	}

	/** Separation along the travel tells the two halves of a stride apart, low toes which foot stands. */
	FVector3f Features(const FVector3f& Left, const FVector3f& Right, const FVector3f& Direction, double Floor)
	{
		const auto Lift = [Floor](double Height) { return float(0.45 * FMath::SmoothStep(Floor + 0.012, Floor + 0.11, Height)); };
		return FVector3f(float(FMath::Clamp(double(FVector3f::DotProduct(Left - Right, Direction)), -0.6, 0.6)), Lift(Left.Y), Lift(Right.Y));
	}

	bool Prepare(FMotionClip& Clip, double Seconds, const TArray<FVector3f>& Track)
	{
		const int32 Count = Clip.Poses.Num() - 1;
		if (Count < 4 || !(Seconds > 0.) || !FMath::IsFinite(Seconds))
		{
			return false;
		}
		Clip.Rate = Count / Seconds;
		FVector3f Velocity = (Track.Last() - Track[0]) / float(Seconds);
		Velocity.Y = 0.f;
		Clip.Speed = Velocity.Size();
		const bool bOnce = Clip.Name.StartsWith(SamplePrefix) && !Clip.Name.Contains(TEXT("_Loop_"));
		if (Velocity.ContainsNaN() || (bOnce ? Count <= 2 * Soon : Clip.Speed < 0.1))
		{
			return false;
		}
		// One that turns back may have got nowhere.
		Clip.Direction = Velocity.GetSafeNormal(0.01f, FVector3f(0.f, 0.f, 1.f));
		for (int32 K = 0; K < Count; ++K)
		{
			if (bOnce)
			{
				const int32 From = FMath::Max(0, K - 1), To = FMath::Min(Count, K + 1);
				Clip.Ways.Add((Track[To] - Track[From]) * FVector3f(1.f, 0.f, 1.f) * float(Clip.Rate / (To - From)));
			}
			const FVector3f Way = bOnce ? Clip.Ways[K].GetSafeNormal(0.01f, Clip.Direction) : Clip.Direction;
			const TArray<FVector3f>& Pose = Clip.Poses[K];
			for (const FVector3f& Joint : Pose)
			{
				if (Joint.ContainsNaN())
				{
					return false;
				}
			}
			Clip.Feet.Add(Features(Pose[14], Pose[18], Way, 0.));
			Clip.Swing.Add(Pose[7] - Pose[10]);
		}
		return true;
	}
}

FString FMotionBank::DefaultFile()
{
	return FPaths::ProjectContentDir() / TEXT("Local/motion.bin");
}

FString FMotionBank::EngineFile()
{
	return FPaths::ProjectContentDir() / TEXT("Local/engine.bin");
}

FString FMotionBank::BricksFile()
{
	return FPaths::ProjectContentDir() / TEXT("Local/bricks.bin");
}

FString FMotionBank::SampleFile()
{
	return FPaths::ProjectContentDir() / TEXT("Local/sample.bin");
}

bool FMotionBank::Read(const FString& File, TMap<FString, FMotionClip>& Found, TMap<FString, FMotionClip>& Actions)
{
	TArray<uint8> Raw;
	if (!FFileHelper::LoadFileToArray(Raw, *File, FILEREAD_Silent) || Raw.Num() < 12
		|| FMemory::Memcmp(Raw.GetData(), "MOTION01", 8) != 0)
	{
		return false;
	}
	FMemoryReader Reader(Raw);
	Reader.Seek(8);
	uint32 Count = 0;
	Reader << Count;
	for (uint32 I = 0; I < Count; ++I)
	{
		uint32 Length = 0, Samples = 0, Joints = 0;
		double Seconds = 0.;
		Reader << Length;
		if (Reader.IsError() || Length > 256)
		{
			return false;
		}
		TArray<UTF8CHAR> Name;
		Name.SetNumZeroed(Length + 1);
		Reader.Serialize(Name.GetData(), Length);
		Reader << Seconds << Samples << Joints;
		if (Reader.IsError() || Joints != JointCount || Samples == 0
			|| Samples > (Raw.Num() - Reader.Tell()) / (12 * (JointCount + 1)))
		{
			return false;
		}
		const auto Read = [&](TArray<FVector3f>& Into, uint32 Number)
		{
			Into.Reserve(Number);
			for (uint32 K = 0; K < Number; ++K)
			{
				FVector3f V;
				Reader << V;
				Into.Add(V);
			}
		};
		FMotionClip Clip;
		Clip.Name = FString(Name.GetData());
		Clip.Poses.SetNum(Samples);
		for (TArray<FVector3f>& Pose : Clip.Poses)
		{
			Read(Pose, JointCount);
		}
		TArray<FVector3f> Track;
		Read(Track, Samples);
		if (!Contains(Names, Clip.Name) && !Clip.Name.StartsWith(EnginePrefix)
			&& !Clip.Name.StartsWith(SamplePrefix))
		{
			if (Samples > 1 && Seconds > 0. && FMath::IsFinite(Seconds))
			{
				Clip.Rate = (Samples - 1) / Seconds;
				Actions.Add(Clip.Name, MoveTemp(Clip));
			}
		}
		else if (Prepare(Clip, Seconds, Track))
		{
			Found.Add(Clip.Name, MoveTemp(Clip));
		}
	}
	return true;
}

bool FMotionBank::Load(const FString& File, FMotionBank& Out)
{
	Out = FMotionBank();
	TMap<FString, FMotionClip> Found;
	if (!Read(File, Found, Out.Actions))
	{
		return false;
	}
	// The order decides between equal matches.
	for (const TCHAR* Name : Names)
	{
		if (FMotionClip* Clip = Found.Find(Name))
		{
			Out.Clips.Add(MoveTemp(*Clip));
		}
	}
	return !Out.Clips.IsEmpty();
}

int32 FMotionBank::Add(const FString& File)
{
	TMap<FString, FMotionClip> Found;
	if (!Read(File, Found, Actions))
	{
		return 0;
	}
	Found.KeySort(TLess<FString>());
	int32 Added = 0;
	for (TPair<FString, FMotionClip>& Item : Found)
	{
		if (!Contains(Names, Item.Key))
		{
			Fastest = Item.Value.IsOnce() ? Fastest : FMath::Max(Fastest, Item.Value.Speed);
			Clips.Add(MoveTemp(Item.Value));
			++Added;
		}
	}
	return Added;
}

const FMotionBank* FMotionBank::Default()
{
	static FMotionBank Bank;
	static const bool bLoaded = [&]()
	{
		if (FParse::Param(FCommandLine::Get(), TEXT("NoLiveMotion")) || !Load(DefaultFile(), Bank))
		{
			return false;
		}
		// The sample alone fits the feet better than both together.
		const bool bSample = !FParse::Param(FCommandLine::Get(), TEXT("NoSample")) && Bank.Add(SampleFile()) > 0;
		if (!bSample && !FParse::Param(FCommandLine::Get(), TEXT("NoEngineMotion")))
		{
			Bank.Add(EngineFile());
		}
		if (!FParse::Param(FCommandLine::Get(), TEXT("NoBricks")))
		{
			Bank.Add(BricksFile());
		}
		return true;
	}();
	return bLoaded ? &Bank : nullptr;
}

void FLiveMotion::Reset()
{
	Clip = nullptr;
	Weight = 0.;
	Cursor = 0.;
	Velocity = FVector3f::ZeroVector;
	SearchIn = 0;
	Pose.Reset();
}

/** Stays in the stride while its next pose fits. Leaving it costs extra. */
void FLiveMotion::Choose(double Speed, const FVector3f& Direction, const FVector3f& Feet)
{
	double Cost = UE_BIG_NUMBER;
	const FMotionClip* Pick = nullptr;
	int32 Frame = 0;
	const FVector3f Swing = Pose.IsEmpty() ? FVector3f::ZeroVector : Pose[7] - Pose[10];
	for (const FMotionClip& C : Bank->Clips)
	{
		const double Base = C.IsOnce() ? 0. : 1.45 * (1. - FVector3f::DotProduct(C.Direction, Direction))
			+ 0.24 * FMath::Square(FMath::Min(Speed, Bank->Fastest) - C.Speed);
		if (Base >= Cost)
		{
			continue;
		}
		const int32 Count = C.Feet.Num();
		const int32 End = C.IsOnce() ? Count - Soon : Count;
		for (int32 K = 0; K < End; K += 2)
		{
			// Most are ruled out by the feet alone.
			double Error = Base + FVector3f::DistSquared(C.Feet[K], Feet);
			if (Error >= Cost)
			{
				continue;
			}
			if (C.IsOnce())
			{
				const FVector3f& Way = C.Ways[K];
				const double Pace = Way.Size();
				Error += 1.45 * (1. - (Pace > 0.3 ? FVector3f::DotProduct(Way, Direction) / Pace : 1.))
					+ 0.24 * FMath::Square(FMath::Min(Speed, Bank->Fastest) - Pace);
			}
			if (Error >= Cost)
			{
				continue;
			}
			if (Clip)
			{
				Error += 0.24 * FVector3f::DistSquared(Swing, C.Swing[K]);
				if (Clip == &C)
				{
					const double Gap = FMath::Abs(K - Cursor);
					Error += FMath::Min(0.30, 0.005 * FMath::Square(C.IsOnce() ? Gap : FMath::Min(Gap, Count - Gap)));
				}
				else
				{
					Error += 0.18;
				}
			}
			if (Error < Cost)
			{
				Cost = Error;
				Pick = &C;
				Frame = K;
			}
		}
	}
	if (!Pick)
	{
		return;
	}
	const double Half = 0.5 * Pick->Feet.Num();
	if (Pick != Clip || FMath::Abs(Wrap(Cursor - Frame + Half, 2. * Half) - Half) > 2.)
	{
		Clip = Pick;
		Cursor = Frame;
	}
}

void FLiveMotion::Update(const FSimPlayer& Player, const FVector& InRoot, const FVector& InFace, int32 Tick)
{
	const FVector3f Root(InRoot);
	const FVector3f Face(InFace);
	const int32 Elapsed = Tick - LastTick;
	const FVector3f Step = (Root - LastRoot) * FVector3f(1.f, 0.f, 1.f);
	const bool bFirst = LastTick < 0;
	LastRoot = Root;
	LastTick = Tick;
	if (Bank->Clips.IsEmpty() || bFirst || Elapsed < 0 || Elapsed > 8 || Step.SizeSquared() > 0.75
		|| Contains(Physical, Player.Drive) || Contains(Inactive, Player.Phase)
		|| Player.Balance < 0.72 || Root.Y < 0.78 || Root.Y > 0.99)
	{
		Reset();
		return;
	}
	if (Elapsed == 0)
	{
		return;
	}
	const double Seconds = Elapsed / 120.;
	Velocity = FMath::Lerp(Velocity, Step / float(Seconds), float(1. - FMath::Exp(-18. * Seconds)));
	const double Speed = Velocity.Size();
	if (Speed < 0.28)
	{
		Reset();
		return;
	}
	const FVector3f Direction = Velocity / float(Speed);
	if (Clip && Clip->IsOnce())
	{
		const double Pace = Clip->Ways[FMath::FloorToInt32(Cursor)].Size();
		Cursor += Seconds * Clip->Rate * (Pace > 0.5 ? FMath::Clamp(Speed / Pace, 0.75, 1.33) : 1.);
		if (Cursor >= Clip->Feet.Num() - 1)
		{
			// Over. Look for what comes now.
			Clip = nullptr;
			Cursor = 0.;
			SearchIn = 0;
		}
	}
	else if (Clip)
	{
		Cursor = Wrap(Cursor + Seconds * Clip->Rate * FMath::Clamp(Speed / Clip->Speed, 0.75, 1.33), Clip->Feet.Num());
	}
	const FVector3f Feet = Features(FVector3f(Player.Points[3]), FVector3f(Player.Points[4]), Direction, 0.085);
	if (SearchIn <= 0)
	{
		const FVector3f Left = FVector3f::CrossProduct(FVector3f(0.f, 1.f, 0.f), Face);
		Choose(Speed, FVector3f(FVector3f::DotProduct(Direction, Left), 0.f, FVector3f::DotProduct(Direction, Face)), Feet);
		SearchIn = 3;
	}
	--SearchIn;
	if (!Clip)
	{
		return;
	}
	const int32 K = FMath::FloorToInt32(Cursor);
	const TArray<FVector3f>& A = Clip->Poses[K];
	const TArray<FVector3f>& B = Clip->Poses[Clip->IsOnce() ? K + 1 : (K + 1) % Clip->Feet.Num()];
	Miss = FVector3f::Dist(Clip->Feet[K], Feet);
	if (Pose.IsEmpty())
	{
		Pose = A;
	}
	// Ease into the limbs. Where the player is stays untouched.
	const float Mix = float(1. - FMath::Exp(-25. * Seconds));
	for (const int32 J : {5, 6, 7, 8, 9, 10, 11, 12, 13, 15, 16, 17})
	{
		Pose[J] = FMath::Lerp(Pose[J], FMath::Lerp(A[J], B[J], float(Cursor - K)), Mix);
	}
	const double Amount = 0.72 * FMath::SmoothStep(0.28, 1.7, Speed) * FMath::SmoothStep(0.72, 0.93, Player.Balance);
	Weight += FMath::Clamp(Amount - Weight, -5.4 * Seconds, 5.4 * Seconds);
}
