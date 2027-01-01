#include "Async/ParallelFor.h"
#include "HAL/FileManager.h"
#include "HAL/PlatformTime.h"
#include "Misc/AutomationTest.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Play/LiveCamera.h"
#include "Play/LiveInput.h"
#include "Play/LiveSetup.h"
#include "Sim/LiveSession.h"
#include "UI/LiveNotes.h"

#if WITH_DEV_AUTOMATION_TESTS

namespace
{
	constexpr EAutomationTestFlags Flags =
		EAutomationTestFlags::EditorContext | EAutomationTestFlags::ClientContext | EAutomationTestFlags::EngineFilter;

	/** Plays as fast as the simulator answers. Seen gets every state and may use the keys. False from it ends the play. */
	FString Play(const FString& Arguments, int32 Steps, TFunctionRef<bool(const FSimState&, FLiveInput&)> Seen)
	{
		FLiveSession Session;
		FLiveInput Pad;
		Session.Start(Arguments);
		bool bOn = true;
		const double End = FPlatformTime::Seconds() + 60.;
		while (bOn && Session.State().Tick < 4 * Steps && !Session.IsDone())
		{
			if (!Session.Advance(FLiveSession::Step, [&] { return Pad.Sample(FLiveSession::Step); },
				[&](const FSimState& State) { bOn &= Seen(State, Pad); }))
			{
				return Session.Error();
			}
			if (FPlatformTime::Seconds() > End)
			{
				return TEXT("too slow");
			}
		}
		return FString();
	}

	FLiveSetup Practice(ELiveWing Wing)
	{
		FLiveSetup Out;
		Out.Wing = Wing;
		return Out;
	}

	double Across(const FSimPlayer& Player) { return Player.Points[2].X; }
}

/** Every combination of the switches gives the line of live_match.gd. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FModeArgumentsTest, "FootBall.Live.Modes.Arguments", Flags)
bool FModeArgumentsTest::RunTest(const FString&)
{
	for (int32 Bits = 0; Bits < 48; ++Bits)
	{
		FLiveSetup Setup;
		Setup.PairFile = TEXT("P");
		Setup.DribbleFile = TEXT("D");
		const bool bAerial = Bits & 1, bSquare = Bits & 2, bPair = Bits & 4, bDribble = Bits & 8;
		const ELiveWing Wing = static_cast<ELiveWing>(Bits / 16);
		Setup.Aerial = bAerial ? 317 : 0;
		if (bSquare)
		{
			Setup.ToggleSquareUp();
		}
		Setup.bPair = bPair;
		Setup.bDribble = bDribble;
		Setup.Wing = Wing;
		TArray<FString> Want = {TEXT("--live --match 11 --seconds 20 --seed 7 --blue wide --red balanced")};
		if (bAerial || bSquare)
		{
			Want.Add(TEXT("--aerial-ai 317"));
			if (bSquare)
			{
				Want.Add(TEXT("--square-up"));
			}
		}
		else if (bPair || bDribble)
		{
			Want.Add(TEXT("--composure"));
		}
		else if (Wing != ELiveWing::None)
		{
			Want.Add(TEXT("--contact-physics"));
		}
		if (bPair)
		{
			Want.Add(TEXT("--pair P"));
		}
		if (bDribble)
		{
			Want.Add(TEXT("--dribble D"));
		}
		if (Wing != ELiveWing::None)
		{
			Want.Add(Wing == ELiveWing::Left ? TEXT("--wing-start left") : TEXT("--wing-start right"));
		}
		Want.Add(TEXT("--replay \"R R\""));
		TestEqual(FString::Printf(TEXT("switches %d"), Bits), Setup.Arguments(20, 7, TEXT("R R")), FString::Join(Want, TEXT(" ")));
	}
	FLiveSetup Setup;
	Setup.ToggleSquareUp();
	TestTrue(TEXT("squaring up brings the aerial reads"), Setup.bSquareUp && Setup.Aerial == 317);
	Setup.ToggleAerial();
	TestTrue(TEXT("and goes off with them"), !Setup.bSquareUp && Setup.Aerial == 0);
	Setup.Read(TEXT("-Wing=left -AerialAI=12 -Pair -Dribble=C:/d.bin"));
	TestTrue(TEXT("read from the command line"), Setup.Wing == ELiveWing::Left && Setup.Aerial == 12 && !Setup.bSquareUp
		&& Setup.bPair && Setup.PairFile.EndsWith(TEXT("pair.bin")) && Setup.bDribble && Setup.DribbleFile == TEXT("C:/d.bin"));
	Setup.SwapWing();
	TestTrue(TEXT("the other wing"), Setup.Wing == ELiveWing::Right);
	return true;
}

/** tools/check_live_cross.gd: the start stands still, a cross from either wing, its touches, the same again. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FModePracticeTest, "FootBall.Live.Modes.Practice", Flags)
bool FModePracticeTest::RunTest(const FString&)
{
	for (const ELiveWing Wing : {ELiveWing::Right, ELiveWing::Left})
	{
		const bool bLeft = Wing == ELiveWing::Left;
		const FString Name = bLeft ? TEXT("left: ") : TEXT("right: ");
		const double Side = bLeft ? -1. : 1.;
		const FString Arguments = Practice(Wing).Arguments(20, 0);

		// The clock waits for the first key, however long that takes.
		FLiveSession Session;
		FLiveInput Pad;
		Session.Start(Arguments);
		int32 States = 0;
		FSimState First;
		const auto Next = [&] { return Session.State().Tick == 0 && Pad.IsIdle() ? FString() : Pad.Sample(FLiveSession::Step); };
		const auto Seen = [&](const FSimState& State) { First = States++ ? First : State; };
		const double End = FPlatformTime::Seconds() + 20.;
		while (!Session.HasState() && Session.Error().IsEmpty() && FPlatformTime::Seconds() < End)
		{
			Session.Advance(0.1, Next, Seen);
		}
		for (int32 I = 0; I < 60; ++I)
		{
			Session.Advance(0.1, Next, Seen);
		}
		TestTrue(Name + TEXT("waits at the start"), States == 1 && Session.State().Tick == 0);
		TestTrue(Name + TEXT("the winger has the ball on that side"), First.Selected > 0 && First.Selected < 11 && Across(First.Players[First.Selected]) * Side > 20.);
		TestTrue(Name + TEXT("out wide"), First.Ball.X * Side > 20.);
		FLiveCamera Camera;
		Camera.Update(First, 16. / 9.);
		for (const FVector& Point : {FVector(-5. * Side, 1.6, -43.), FVector(0., 2.44, -52.5), FVector(0., 0., -34.), First.Ball})
		{
			const FVector2D On = Camera.Project(Point);
			TestTrue(Name + FString::Printf(TEXT("%s is in the picture, at %s"), *Point.ToString(), *On.ToString()),
				On.GetAbsMax() < 0.95);
		}
		Pad.Key(EKeys::W, true);
		for (int32 I = 0; I < 200 && States < 8; ++I)
		{
			Session.Advance(FLiveSession::Step, Next, Seen);
		}
		TestTrue(Name + TEXT("moving starts the clock"), States >= 8);
		Session.Stop();

		// Inwards and forwards with a charged L, twice: a retry is the same again.
		FString Story[2];
		for (FString& Told : Story)
		{
			FootBallNotes::FDrill Drill;
			bool bCross = false;
			double High = 0;
			int32 Most = 0;
			const FString Error = Play(Arguments, 130, [&](const FSimState& State, FLiveInput& Keys)
			{
				if (State.Tick == 0)
				{
					Keys.Key(bLeft ? EKeys::D : EKeys::A, true);
					Keys.Key(EKeys::W, true);
					Keys.Key(EKeys::L, true);
				}
				if (State.Tick == 48)
				{
					Keys.Key(EKeys::L, false);
				}
				Drill.Read(State);
				Most = FMath::Max(Most, Drill.Touches().Num());
				for (const FSimContact& Contact : State.Contacts)
				{
					if (Contact.Action == TEXT("cross"))
					{
						bCross = true;
						TestTrue(Name + TEXT("only the cross is listed"), Drill.Touches().Num() == 1 && Drill.Touches()[0].Who.Contains(TEXT("傳中"))
							&& Drill.Touches()[0].bBlue && Contact.After > 10.);
						Told += Drill.Touches()[0].Who + Drill.Touches()[0].Speed;
					}
				}
				High = FMath::Max(High, bCross ? State.Ball.Y : 0.);
				Told += FString::Printf(TEXT(" %.4f"), State.Ball.X);
				return true;
			});
			TestEqual(Name + TEXT("error"), Error, FString());
			TestTrue(Name + TEXT("the ball is crossed through the air"), bCross && High > 1.);
			TestTrue(Name + TEXT("never more than three touches"), Most > 0 && Most <= 3);
		}
		TestTrue(Name + TEXT("a retry is the same again"), Story[0] == Story[1] && !Story[0].IsEmpty());
	}
	return true;
}

/** tools/check_live_pair.gd and check_live_dribble.gd: the models order play, and without them the match goes on. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FModeModelsTest, "FootBall.Live.Modes.Models", Flags)
bool FModeModelsTest::RunTest(const FString&)
{
	const FLiveSetup Usual;
	if (!TestTrue(TEXT("the model files, see make pair and make carry"), Usual.HasPair() && Usual.HasDribble()))
	{
		return false;
	}
	const FString Folder = FPaths::ConvertRelativePathToFull(FPaths::ProjectIntermediateDir() / TEXT("Modes"));
	const auto Damaged = [&](const FString& File)
	{
		TArray<uint8> Bytes;
		FFileHelper::LoadFileToArray(Bytes, *File);
		Bytes[Bytes.Num() / 2] ^= 0xff;
		const FString Out = Folder / TEXT("damaged ") + FPaths::GetCleanFilename(File);
		FFileHelper::SaveArrayToFile(Bytes, *Out);
		return Out;
	};
	struct FCase { FString Name; FLiveSetup Setup; bool bOn; };
	TArray<FCase> Cases;
	for (const bool bPair : {true, false})
	{
		const FString Kind = bPair ? TEXT("pair") : TEXT("dribble");
		const FString& Good = bPair ? Usual.PairFile : Usual.DribbleFile;
		for (const FString& File : {Good, Damaged(Good), Folder / TEXT("not there.bin")})
		{
			FLiveSetup Setup = bPair ? Practice(ELiveWing::Right) : FLiveSetup();
			(bPair ? Setup.bPair : Setup.bDribble) = true;
			(bPair ? Setup.PairFile : Setup.DribbleFile) = File;
			Cases.Add({Kind + TEXT(" ") + FPaths::GetBaseFilename(File), Setup, File == Good});
		}
	}
	TArray<TArray<FString>> Problems;
	Problems.SetNum(Cases.Num());
	ParallelFor(Cases.Num(), [&](int32 I)
	{
		const FCase& Case = Cases[I];
		const bool bPair = Case.Setup.bPair;
		const auto Need = [&](bool bTrue, const FString& What) { bTrue ? void() : void(Problems[I].AddUnique(Case.Name + TEXT(": ") + What)); };
		int32 Ordered = 0, Steps = 0;
		FString Last;
		const FString Error = Play(Case.Setup.Arguments(60, bPair ? 0 : 3), bPair ? 120 : 420, [&](const FSimState& State, FLiveInput& Keys)
		{
			if (bPair && State.Tick == 0)
			{
				Keys.Key(EKeys::A, true);
				Keys.Key(EKeys::L, true);
			}
			if (bPair && State.Tick == 12)
			{
				Keys.Key(EKeys::L, false);
			}
			if (bPair && State.Tick == 48)
			{
				Keys.Key(EKeys::A, false);
			}
			const FSimAdvice& Advice = bPair ? State.Pair : State.Dribble;
			Need(Advice.bPresent && Advice.bOn == Case.bOn, TEXT("on is wrong"));
			const FString Line = bPair ? FString::Join(FootBallNotes::Pair(State, FString()), TEXT(" ")) : FootBallNotes::Dribble(State);
			Last = Line;
			if (Case.bOn)
			{
				const bool bNow = bPair ? State.Pair.Runner >= 0 && State.Pair.Runner < 11 : State.Dribble.Player >= 11;
				Ordered += bNow;
				Need(bPair || State.Dribble.Player < 0 || State.Dribble.Player >= 11, TEXT("blue is led"));
			}
			else
			{
				Need(Line.Contains(TEXT("模型檔")), TEXT("F3 does not tell why: ") + Line);
			}
			++Steps;
			return true;
		});
		Need(Error.IsEmpty(), Error);
		Need(Steps > 90, TEXT("the match did not go on"));
		Need(!Case.bOn || Ordered > 0, TEXT("the model ordered nothing, last: ") + Last);
	});
	for (const TArray<FString>& Found : Problems)
	{
		for (const FString& Problem : Found)
		{
			AddError(Problem);
		}
	}
	IFileManager::Get().DeleteDirectory(*Folder, false, true);
	return true;
}

/** tools/check_live_aerial.gd: with the aerial reads on, J sends headers to a mate. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FModeAerialTest, "FootBall.Live.Modes.Aerial", Flags)
bool FModeAerialTest::RunTest(const FString&)
{
	TArray<FString> Problems;
	Problems.SetNum(2);
	TArray<int32> Headers;
	Headers.SetNumZeroed(2);
	ParallelFor(2, [&](int32 I)
	{
		FLiveSetup Setup = Practice(I ? ELiveWing::Left : ELiveWing::Right);
		Setup.ToggleSquareUp();
		for (int32 Seed = 1; Seed <= 5; ++Seed)
		{
			Problems[I] += Play(Setup.Arguments(20, Seed), 150, [&](const FSimState& State, FLiveInput& Keys)
			{
				const int32 Step = State.Tick / 4;
				if (Step == 0 || Step == 10)
				{
					Keys.Key(EKeys::L, Step == 0);
				}
				if (Step >= 30 && Step % 15 < 2)
				{
					Keys.Key(EKeys::J, Step % 15 == 0);
				}
				for (const FSimContact& Contact : State.Contacts)
				{
					Headers[I] += Contact.Action == TEXT("header") && Contact.Player < 11;
				}
				return true;
			});
		}
	});
	TestEqual(TEXT("errors"), Problems[0] + Problems[1], FString());
	TestTrue(FString::Printf(TEXT("blue heads crosses, %d right and %d left"), Headers[0], Headers[1]), Headers[0] > 0 && Headers[1] > 0);
	return true;
}

/** A pass is not run away from while its direction stays pressed, and the player takes over with a new one. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FModeReceiveTest, "FootBall.Live.Modes.Receive", Flags)
bool FModeReceiveTest::RunTest(const FString&)
{
	constexpr int32 Seeds = 12;
	TArray<FIntVector> Counts;
	Counts.SetNumZeroed(Seeds);
	TArray<FString> Problems;
	Problems.SetNum(Seeds);
	ParallelFor(Seeds, [&](int32 I)
	{
		int32 Passer = INDEX_NONE, Since = 0, Held = 0, Receiver = INDEX_NONE;
		FKey Way;
		Problems[I] = Play(FLiveSetup().Arguments(60, I + 1), 1800, [&](const FSimState& State, FLiveInput& Keys)
		{
			const auto Release = [&] { if (Way.IsValid()) { Keys.Key(Way, false); } Way = FKey(); Passer = INDEX_NONE; Held = 0; };
			if (Passer != INDEX_NONE)
			{
				if (State.Owner == INDEX_NONE && State.Selected != Passer)
				{
					Receiver = State.Selected;
				}
				if (State.Tick - Since > 60 && State.Owner != INDEX_NONE && State.Owner != Passer)
				{
					++Counts[I].X;
					Counts[I].Y += State.Owner < 11;
					Counts[I].Z += State.Owner == Receiver;
					Release();
				}
				else if (State.Tick - Since > 480)
				{
					++Counts[I].X;
					Release();
				}
			}
			else if (State.Owner > 0 && State.Owner < 11 && State.Owner == State.Selected && ++Held > 10)
			{
				// Towards the nearest mate in front of one of the four keys.
				const FVector At = State.Players[State.Owner].Points[2];
				const TTuple<FKey, FVector> Ways[] = {{EKeys::D, FVector(1, 0, 0)}, {EKeys::A, FVector(-1, 0, 0)}, {EKeys::W, FVector(0, 0, -1)}, {EKeys::S, FVector(0, 0, 1)}};
				double Best = 1e9;
				for (int32 J = 1; J < 11; ++J)
				{
					const FVector To = (State.Players[J].Points[2] - At) * FVector(1, 0, 1);
					for (const auto& [Key, Axis] : Ways)
					{
						if (J != State.Owner && To.Size() > 6. && FVector::DotProduct(To.GetSafeNormal(), Axis) > 0.9 && To.Size() < Best)
						{
							Best = To.Size();
							Way = Key;
						}
					}
				}
				if (Best < 24.)
				{
					Passer = State.Owner;
					Since = State.Tick;
					Receiver = INDEX_NONE;
					Keys.Key(Way, true);
					Keys.Key(EKeys::J, true);
					Keys.Key(EKeys::J, false);
				}
				else
				{
					Way = FKey();
				}
			}
			return true;
		});
	});
	FIntVector Sum(0);
	for (const FIntVector& Count : Counts)
	{
		Sum += Count;
	}
	TestEqual(TEXT("errors"), FString::Join(Problems, TEXT("")), FString());
	// Before the receiver came to the ball on his own it was one in twenty.
	TestTrue(FString::Printf(TEXT("of %d passes with the key held, blue gets %d, the chosen player %d"), Sum.X, Sum.Y, Sum.Z),
		Sum.X > 30 && Sum.Y * 2 > Sum.X);
	AddInfo(FString::Printf(TEXT("of %d passes with the key held, blue gets %d, the chosen player %d"), Sum.X, Sum.Y, Sum.Z));
	return true;
}

#endif
