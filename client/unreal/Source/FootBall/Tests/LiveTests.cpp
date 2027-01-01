#include "Async/ParallelFor.h"
#include "Body/SimpleFigure.h"
#include "Dom/JsonObject.h"
#include "HAL/PlatformTime.h"
#include "Misc/AutomationTest.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Misc/SecureHash.h"
#include "Play/LiveCamera.h"
#include "Play/LiveInput.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"
#include "Sim/Coords.h"
#include "Sim/LiveSession.h"

#if WITH_DEV_AUTOMATION_TESTS

namespace
{
	constexpr EAutomationTestFlags Flags =
		EAutomationTestFlags::EditorContext | EAutomationTestFlags::ClientContext | EAutomationTestFlags::EngineFilter;

	FString Repository(const TCHAR* Path)
	{
		return FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / TEXT("../..") / Path);
	}

	FString Match(int32 Seconds, int32 Seed = 39)
	{
		return FString::Printf(TEXT("--live --match 11 --seconds %d --seed %d --blue wide --red balanced"), Seconds, Seed);
	}

	/** Every state of a recorded case, one line each. */
	bool Lines(const FString& File, TArray<TArray<uint8>>& Out)
	{
		TArray<uint8> Raw;
		if (!FFileHelper::LoadFileToArray(Raw, *File))
		{
			return false;
		}
		for (int32 From = 0, I = 0; I < Raw.Num(); ++I)
		{
			if (Raw[I] == '\n')
			{
				Out.Emplace(Raw.GetData() + From, I + 1 - From);
				From = I + 1;
			}
		}
		return true;
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FCoordsTest, "FootBall.Sim.Coords", Flags)
bool FCoordsTest::RunTest(const FString&)
{
	using namespace FootBallCoords;
	TestEqual(TEXT("right of the screen"), Position(FVector(1, 0, 0)), FVector(0, 100, 0));
	TestEqual(TEXT("up"), Position(FVector(0, 1, 0)), FVector(0, 0, 100));
	TestEqual(TEXT("up the screen"), Position(FVector(0, 0, -1)), FVector(100, 0, 0));
	// The left of a player who faces up the screen is at -X there and at -Y here.
	const FVector Left = FVector::CrossProduct(FVector(0, 1, 0), FVector(0, 0, -1));
	TestEqual(TEXT("left side"), Position(Left), FVector(0, -100, 0));
	FRandomStream Random(7);
	double Worst = 0, Turned = 0;
	for (int32 I = 0; I < 1000; ++I)
	{
		const FVector P = Random.GetUnitVector() * Random.FRandRange(0.f, 80.f);
		Worst = FMath::Max(Worst, FVector::Dist(ToSim(Position(P)), P) * 100.);
		const FQuat Q(Random.GetUnitVector(), Random.FRandRange(-3.f, 3.f));
		Turned = FMath::Max(Turned, FVector::Dist(Rotation(Q).RotateVector(Direction(P)), Direction(Q.RotateVector(P))));
	}
	TestTrue(FString::Printf(TEXT("there and back within 0.01 cm, is %g"), Worst), Worst < 0.01);
	TestTrue(FString::Printf(TEXT("turning before or after is the same, is %g"), Turned), Turned < 1e-6);
	// A ball rolling up the screen: its top moves the same way.
	const FQuat Roll(FVector(-1, 0, 0), 0.1);
	TestTrue(TEXT("ball rolls forward"), Rotation(Roll).RotateVector(FVector(0, 0, 1)).X > 0.05);
	return true;
}

/** The whole chain under the recorded commands: pipes, pacing, parser, hashes. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FBaselineTest, "FootBall.Sim.Baseline", Flags)
bool FBaselineTest::RunTest(const FString&)
{
	FString Text;
	TSharedPtr<FJsonObject> Book;
	if (!FFileHelper::LoadFileToString(Text, *Repository(TEXT("tools/live_baseline.json")))
		|| !FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Text), Book))
	{
		AddError(TEXT("tools/live_baseline.json is missing"));
		return false;
	}
	TArray<FString> Names;
	for (const auto& Pair : Book->Values)
	{
		Names.Add(FString(*Pair.Key));
	}
	TArray<FString> Problems;
	Problems.SetNum(Names.Num());
	ParallelFor(Names.Num(), [&](int32 Case)
	{
		const TSharedPtr<FJsonObject> Entry = Book->GetObjectField(Names[Case]);
		TArray<FString> Commands, Arguments;
		const FString File = Repository(TEXT("target/ue/live-")) + Names[Case] + TEXT(".in.jsonl");
		if (!FFileHelper::LoadFileToStringArray(Commands, *File))
		{
			Problems[Case] = TEXT("run python tools/record_live.py first");
			return;
		}
		Entry->TryGetStringArrayField(TEXT("args"), Arguments);
		FSimHost Host;
		FSHA1 Hash;
		int32 Count = 0;
		Host.Start(FSimHost::DefaultProgram(), FString::Join(Arguments, TEXT(" ")));
		for (;;)
		{
			TArray<uint8> Line;
			FSimState State;
			FString Error;
			if (!Host.Receive(Line, 10.) || !FSimState::Parse(Line, State, Error) || State.Tick != Count * 4)
			{
				Problems[Case] = FString::Printf(TEXT("state %d: %s %s"), Count, *Error, *Host.Reason());
				return;
			}
			Hash.Update(Line.GetData(), Line.Num());
			++Count;
			if (State.bDone)
			{
				break;
			}
			Host.Send(Commands[Count - 1]);
		}
		if (Hash.Finalize().ToString().ToLower() != Entry->GetStringField(TEXT("states_sha1"))
			|| Count != Entry->GetIntegerField(TEXT("states")))
		{
			Problems[Case] = FString::Printf(TEXT("%d states differ from the baseline"), Count);
		}
	});
	for (int32 I = 0; I < Names.Num(); ++I)
	{
		TestEqual(Names[I], Problems[I], FString());
	}
	return true;
}

/** A full match at the pace of 60 pictures a second, without waiting for the clock. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FMatchTest, "FootBall.Live.Match", Flags)
bool FMatchTest::RunTest(const FString&)
{
	FLiveSession Session;
	FLiveInput Pad;
	Session.Start(Match(120));
	int32 States = 0;
	bool bFinite = true;
	double Longest = 0;
	const double End = FPlatformTime::Seconds() + 60.;
	while (!Session.IsDone() && FPlatformTime::Seconds() < End)
	{
		const double Before = FPlatformTime::Seconds();
		if (!Session.Advance(1. / 60., [&] { return Pad.Sample(FLiveSession::Step); }, [&](const FSimState& State)
			{
				++States;
				for (const FSimPlayer& Player : State.Players)
				{
					bFinite &= FFigurePose::From(Player).IsFinite();
				}
			}))
		{
			break;
		}
		Longest = FMath::Max(Longest, FPlatformTime::Seconds() - Before);
	}
	TestEqual(TEXT("error"), Session.Error(), FString());
	TestEqual(TEXT("states"), States, 3601);
	TestEqual(TEXT("last tick"), Session.State().Tick, 14400);
	TestTrue(TEXT("finite joints"), bFinite);
	AddInfo(FString::Printf(TEXT("longest wait of the game thread %.2f ms"), Longest * 1000.));
	return true;
}

/** Arrow keys mean the same on the screen in both halves. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDirectionTest, "FootBall.Live.Directions", Flags)
bool FDirectionTest::RunTest(const FString&)
{
	FLiveCamera Camera;
	FSimState Still;
	Camera.Update(Still, 16. / 9.);
	TestTrue(TEXT("+x is right"), Camera.Project(FVector(5, 0, 0)).X > Camera.Project(FVector::ZeroVector).X + 0.1);
	TestTrue(TEXT("-z is up"), Camera.Project(FVector(0, 0, -5)).Y > Camera.Project(FVector::ZeroVector).Y + 0.1);

	const TTuple<FKey, FVector> Keys[] = {
		{EKeys::D, FVector(1, 0, 0)}, {EKeys::A, FVector(-1, 0, 0)}, {EKeys::W, FVector(0, 0, -1)}, {EKeys::S, FVector(0, 0, 1)},
		{EKeys::Right, FVector(1, 0, 0)}, {EKeys::Up, FVector(0, 0, -1)}};
	TArray<FString> Problems;
	Problems.SetNum(UE_ARRAY_COUNT(Keys) * 2);
	ParallelFor(Problems.Num(), [&](int32 Case)
	{
		const auto& [Key, Way] = Keys[Case / 2];
		// 20 seconds, so the ends change after 10. A runner first has to brake and
		// turn: hold the key for two seconds and measure the speed in the last one.
		const int32 From = (Case % 2 ? 13 : 3) * 120;
		FLiveSession Session;
		FLiveInput Pad;
		Session.Start(Match(20));
		FVector Before;
		int32 Who = INDEX_NONE;
		double Best = 0;
		const double End = FPlatformTime::Seconds() + 30.;
		while (Session.State().Tick < From + 240 && !Session.IsDone() && FPlatformTime::Seconds() < End)
		{
			if (!Session.Advance(1. / 30., [&] { return Pad.Sample(FLiveSession::Step); }, [&](const FSimState& State)
				{
					if (State.Tick == From)
					{
						Pad.Key(Key, true);
					}
					const FVector At = State.Players[State.Selected].Points[2];
					if (State.Selected == Who && State.Tick > From + 120)
					{
						Best = FMath::Max(Best, FVector::DotProduct(At - Before, Way) * 30.);
					}
					Who = State.Selected;
					Before = At;
				}))
			{
				break;
			}
		}
		if (Best < 3.)
		{
			Problems[Case] = FString::Printf(TEXT("%.2f m/s %s"), Best, *Session.Error());
		}
	});
	for (int32 I = 0; I < Problems.Num(); ++I)
	{
		TestEqual(Keys[I / 2].Key.ToString() + (I % 2 ? TEXT(" second half") : TEXT(" first half")), Problems[I], FString());
	}
	return true;
}

/** Restarting and leaving never leaves a simulator behind. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FRestartTest, "FootBall.Sim.Restart", Flags)
bool FRestartTest::RunTest(const FString&)
{
	TSet<uint32> Ids;
	{
		FLiveSession Session;
		FLiveInput Pad;
		for (int32 I = 0; I < 20; ++I)
		{
			TestTrue(TEXT("started"), Session.Start(Match(120, I + 1)));
			Ids.Add(Session.Process().ProcessId());
			const double End = FPlatformTime::Seconds() + 10.;
			// Some are left at once, some in the middle of an exchange.
			while (I % 2 && Session.State().Tick < 40 && FPlatformTime::Seconds() < End)
			{
				Session.Advance(1. / 30., [&] { return Pad.Sample(FLiveSession::Step); }, [](const FSimState&) {});
			}
			TestEqual(TEXT("error"), Session.Error(), FString());
		}
	}
	int32 Left = 0;
	for (const uint32 Id : Ids)
	{
		Left += FPlatformProcess::IsApplicationRunning(Id);
	}
	TestEqual(TEXT("simulators left"), Left, 0);
	return true;
}

/** A simulator that dies, refuses or is missing gives a message and never blocks. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FFailureTest, "FootBall.Sim.Failure", Flags)
bool FFailureTest::RunTest(const FString&)
{
	FLiveInput Pad;
	const auto Run = [&](FLiveSession& Session, int32 KillAt)
	{
		double Longest = 0;
		const double End = FPlatformTime::Seconds() + 8.;
		while (FPlatformTime::Seconds() < End)
		{
			if (KillAt && Session.State().Tick >= KillAt)
			{
				FProcHandle Process = FPlatformProcess::OpenProcess(Session.Process().ProcessId());
				FPlatformProcess::TerminateProc(Process);
				FPlatformProcess::CloseProc(Process);
				KillAt = 0;
			}
			const double Before = FPlatformTime::Seconds();
			const bool bGoesOn = Session.Advance(1. / 60., [&] { return Pad.Sample(FLiveSession::Step); }, [](const FSimState&) {});
			Longest = FMath::Max(Longest, FPlatformTime::Seconds() - Before);
			if (!bGoesOn)
			{
				break;
			}
			FPlatformProcess::Sleep(0.001f);
		}
		TestFalse(TEXT("has a message"), Session.Error().IsEmpty());
		TestTrue(FString::Printf(TEXT("no wait above 50 ms, is %.1f"), Longest * 1000.), Longest < 0.05);
	};
	FLiveSession Killed;
	Killed.Start(Match(120));
	Run(Killed, 120);
	FLiveSession Refused;
	Refused.Start(TEXT("--live --match 11 --no-such-option"));
	Run(Refused, 0);
	TestTrue(TEXT("the simulator's own words"), Refused.Error().Contains(TEXT("no-such-option")));
	FSimHost Missing;
	TestFalse(TEXT("missing program"), Missing.Start(TEXT("Z:/no/football-cli.exe"), FString()));
	TestFalse(TEXT("reason"), Missing.Reason().IsEmpty());
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FInputTest, "FootBall.Live.Input", Flags)
bool FInputTest::RunTest(const FString&)
{
	FLiveInput Pad;
	const auto Next = [&Pad]
	{
		TSharedPtr<FJsonObject> Out;
		FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Pad.Sample(FLiveSession::Step)), Out);
		return Out.ToSharedRef();
	};
	TestEqual(TEXT("idle"), Next()->GetNumberField(TEXT("x")), 0.);
	// Pressed and released between two steps.
	Pad.Key(EKeys::D, true);
	Pad.Key(EKeys::D, false);
	TestEqual(TEXT("tap counts once"), Next()->GetNumberField(TEXT("x")), 1.);
	TestEqual(TEXT("and only once"), Next()->GetNumberField(TEXT("x")), 0.);
	Pad.Key(EKeys::W, true);
	Pad.Key(EKeys::D, true);
	TestEqual(TEXT("diagonal"), Next()->GetNumberField(TEXT("z")), -FMath::Sqrt(0.5), 1e-5);
	Pad.Key(EKeys::J, true);
	Pad.Key(EKeys::J, false);
	auto Kick = Next();
	TestEqual(TEXT("pass"), Kick->GetStringField(TEXT("action")), FString(TEXT("pass")));
	TestEqual(TEXT("light"), Kick->GetNumberField(TEXT("power")), 0.3, 1e-5);
	Pad.Key(EKeys::K, true);
	Pad.Key(EKeys::C, true);
	for (int32 I = 0; I < 30; ++I)
	{
		TestEqual(TEXT("nothing while charging"), Next()->GetStringField(TEXT("action")), FString());
	}
	TestEqual(TEXT("fully charged"), Pad.Charge(), 1.);
	Pad.Key(EKeys::K, false);
	Kick = Next();
	TestEqual(TEXT("shot"), Kick->GetStringField(TEXT("action")), FString(TEXT("shot")));
	TestEqual(TEXT("full power"), Kick->GetNumberField(TEXT("power")), 1., 1e-5);
	TestEqual(TEXT("aimed right"), Kick->GetNumberField(TEXT("aim_x")), 1.);
	Pad.Key(EKeys::SpaceBar, true);
	Pad.Key(EKeys::Q, true);
	Kick = Next();
	TestTrue(TEXT("jump and switch"), Kick->GetBoolField(TEXT("jump")) && Kick->GetBoolField(TEXT("switch")));
	TestFalse(TEXT("once for each press"), Next()->GetBoolField(TEXT("jump")));
	Pad.Key(EKeys::L, true);
	Pad.Reset();
	Kick = Next();
	TestTrue(TEXT("nothing held after losing the window"), Kick->GetNumberField(TEXT("x")) == 0. && Pad.Charge() == 0.);
	return true;
}

/** Through every recorded state the ball stays in the safe part, in both views. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FCameraTest, "FootBall.Live.Camera", Flags)
bool FCameraTest::RunTest(const FString&)
{
	for (const TCHAR* Name : {TEXT("plain-30"), TEXT("aerial-120"), TEXT("wing-20")})
	{
		TArray<TArray<uint8>> Raw;
		if (!Lines(Repository(TEXT("target/ue/live-")) + Name + TEXT(".out.jsonl"), Raw))
		{
			AddError(TEXT("run python tools/record_live.py first"));
			return false;
		}
		TArray<FSimState> States;
		States.SetNum(Raw.Num());
		ParallelFor(Raw.Num(), [&](int32 I)
		{
			FString Error;
			FSimState::Parse(Raw[I], States[I], Error);
		});
		for (const FLiveCamera::EView View : {FLiveCamera::EView::Broadcast, FLiveCamera::EView::Overhead})
		{
			FLiveCamera Camera;
			Camera.Use(View);
			int32 Outside = 0, Runner = 0, Playing = 0;
			double Jump = 0;
			FVector Before = FVector::ZeroVector;
			for (const FSimState& State : States)
			{
				Camera.Update(State, 16. / 9.);
				const FVector2D Ball = Camera.Project(State.Ball);
				Outside += FMath::Abs(Ball.X) > FLiveCamera::SafeX + 0.01 || FMath::Abs(Ball.Y) > FLiveCamera::SafeY + 0.01;
				const FVector2D At = Camera.Project(State.Players[State.Selected].Points[2]);
				++Playing;
				Runner += FMath::Abs(At.X) < 1. && FMath::Abs(At.Y) < 1.;
				if (State.Tick)
				{
					Jump = FMath::Max(Jump, FVector::Dist(Camera.Location(), Before));
				}
				Before = Camera.Location();
			}
			const FString Label = FString(Name) + (View == FLiveCamera::EView::Broadcast ? TEXT(" broadcast") : TEXT(" overhead"));
			TestEqual(Label + TEXT(": states with the ball outside"), Outside, 0);
			AddInfo(FString::Printf(TEXT("%s: selected player in the picture %.1f%%, largest camera step %.2f m"),
				*Label, 100. * Runner / Playing, Jump));
		}
	}
	return true;
}

#endif
