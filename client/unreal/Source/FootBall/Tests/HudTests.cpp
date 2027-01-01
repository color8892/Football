#include "Framework/Application/SlateApplication.h"
#include "Layout/ArrangedChildren.h"
#include "Misc/AutomationTest.h"
#include "Play/LiveCamera.h"
#include "Sim/SimState.h"
#include "UI/Home.h"
#include "UI/LiveHud.h"
#include "UI/LiveNotes.h"
#include "Widgets/Input/SButton.h"
#include "Widgets/Text/STextBlock.h"

#if WITH_DEV_AUTOMATION_TESTS

namespace
{
	constexpr EAutomationTestFlags Flags =
		EAutomationTestFlags::EditorContext | EAutomationTestFlags::ClientContext | EAutomationTestFlags::EngineFilter;

	FSimPlayer Standing(double X, double Z)
	{
		FSimPlayer Out;
		const FVector Points[7] = {FVector(X, 1.60, Z - 0.11), FVector(X, 1.32, Z - 0.06), FVector(X, 0.935, Z),
			FVector(X - 0.13, 0.085, Z - 0.13), FVector(X + 0.13, 0.085, Z - 0.13),
			FVector(X - 0.29, 0.93, Z - 0.23), FVector(X + 0.29, 0.93, Z - 0.23)};
		for (int32 I = 0; I < 7; ++I)
		{
			Out.Points[I] = Points[I];
		}
		return Out;
	}

	FSimState Kickoff()
	{
		FSimState Out;
		Out.Seconds = 120;
		Out.TeamSize = 11;
		Out.HalfWidth = 34.;
		Out.HalfLength = 52.5;
		Out.Selected = 9;
		Out.Ball = FVector(0., 0.11, 0.);
		for (int32 I = 0; I < 22; ++I)
		{
			Out.Players.Add(Standing(0., 0.32));
			Out.Energy.Add(1.);
		}
		return Out;
	}
}

/** The scenes of tools/check_live_camera.gd: far switches, a high cross, the other end. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FGuideTest, "FootBall.Live.Guide", Flags)
bool FGuideTest::RunTest(const FString&)
{
	using ETip = FootBallNotes::FGuide::ETip;
	for (const FLiveCamera::EView View : {FLiveCamera::EView::Broadcast, FLiveCamera::EView::Overhead})
	{
		const FString Name = View == FLiveCamera::EView::Broadcast ? TEXT("broadcast: ") : TEXT("overhead: ");
		FLiveCamera Camera;
		Camera.Use(View);
		FSimState State = Kickoff();
		FootBallNotes::FGuide Guide;
		FVector Before = FVector::ZeroVector, BallBefore = State.Ball;
		double WidthBefore = 0, Zoom = 0, Pan = 0;
		int32 Outside = 0, Lost = 0, Wrong = 0, Pinned = 0;
		bool bFirst = true;
		const auto Go = [&](int32 Steps)
		{
			for (int32 I = 0; I < Steps; ++I)
			{
				Camera.Update(State, 16. / 9.);
				Guide = FootBallNotes::Guide(State, Camera);
				const FVector2D Ball = Camera.Project(State.Ball);
				Outside += FMath::Abs(Ball.X) > 0.88 || FMath::Abs(Ball.Y) > 0.78;
				const FVector2D Runner = Camera.Project(State.Players[State.Selected].Points[2]);
				if (Guide.bPin)
				{
					++Pinned;
					const FVector2D Shape(16., 9.);
					Wrong += Guide.Number != State.Selected + 1
						|| FVector2D::DotProduct((Runner * Shape).GetSafeNormal(), (Guide.Pin * Shape).GetSafeNormal()) < 0.97
						|| FMath::Abs(Guide.Pin.X) > 0.97 || FMath::Abs(Guide.Pin.Y) > 0.93;
				}
				else
				{
					Lost += FMath::Abs(Runner.X) > 1. || FMath::Abs(Runner.Y) > 1.;
				}
				if (!bFirst && FVector::Dist(State.Ball, BallBefore) <= 7.)
				{
					Zoom = FMath::Max(Zoom, FMath::Abs(Camera.Width() - WidthBefore));
					// Across the picture, as Godot's check measures it: depth does not show.
					const FVector Moved = Camera.Location() - Before;
					double Sin, Cos;
					FMath::SinCos(&Sin, &Cos, FMath::DegreesToRadians(Camera.Pitch()));
					const double Step = FVector2D(Moved.X, Moved.Y * Cos - Moved.Z * Sin).Size();
					Pan = FMath::Max(Pan, Step);
				}
				bFirst = false;
				Before = Camera.Location();
				BallBefore = State.Ball;
				WidthBefore = Camera.Width();
				State.Tick += 4;
			}
		};
		Go(15);
		// The wide opening pass selects a player 26 m away in one step.
		State.Selected = 8;
		State.Players[8] = Standing(25.84, 5.775);
		Go(31);
		TestFalse(Name + TEXT("pan settles on the receiver"), Guide.bPin);
		State.Selected = 2;
		State.Players[2] = Standing(-26., 50.);
		Go(15);
		TestTrue(Name + TEXT("far switch has an edge mark"), Guide.bPin);
		for (int32 I = 0; I < 40; ++I)
		{
			const double T = I / 39.;
			State.Ball = FVector(-32. * T, 0.11 + FMath::Sin(T * UE_DOUBLE_PI) * 10., -38. * T);
			Go(1);
		}
		State.Selected = State.Owner = 6;
		State.Players[6] = Standing(-32., -38.);
		Go(36);
		TestTrue(Name + TEXT("wing hint"), Guide.Tip == ETip::Cross && !Guide.bPin);
		State.Owner = INDEX_NONE;
		State.Ball = FVector(-30., 2., -36.);
		Go(1);
		TestTrue(Name + TEXT("aerial hint"), Guide.Tip == ETip::Header);
		State.AttackZ = 1.;
		State.Ball = FVector(32., 0.11, 38.);
		State.Players[6] = Standing(32., 38.);
		State.Owner = 6;
		Go(1);
		TestTrue(Name + TEXT("wing hint after changing ends"), Guide.Tip == ETip::Cross && !Guide.bPin);
		TestEqual(Name + TEXT("ball outside"), Outside, 0);
		TestEqual(Name + TEXT("player neither seen nor marked"), Lost, 0);
		TestEqual(Name + TEXT("wrong marks"), Wrong, 0);
		TestTrue(Name + FString::Printf(TEXT("no abrupt zoom, %.2f m wider in a step"), Zoom), Zoom < 2.34);
		TestTrue(Name + FString::Printf(TEXT("no abrupt pan, %.2f m in a step"), Pan), Pan < 1.8);
		AddInfo(Name + FString::Printf(TEXT("%d steps marked, zoom %.2f m, pan %.2f m"), Pinned, Zoom, Pan));
	}
	return true;
}

/** What F3 says, from the lines the simulator sends. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FNotesTest, "FootBall.Live.Notes", Flags)
bool FNotesTest::RunTest(const FString&)
{
	FString Players;
	for (int32 I = 0; I < 22; ++I)
	{
		Players += FString(I ? TEXT(",") : TEXT("")) + TEXT("{\"face\":[0,0,-1],\"boot\":0,\"phase\":\"set\",\"points\":[[0,1,0],[0,1,0],[0,1,0],[0,0,0],[0,0,0],[0,1,0],[0,1,0]]}");
	}
	const auto Read = [&](const TCHAR* Extra)
	{
		const FString Text = FString::Printf(TEXT("{\"tick\":4,\"seconds\":30,\"attack_z\":-1,\"done\":false,\"selected\":3,\"score\":[1,2],")
			TEXT("\"pitch\":{\"n\":11,\"x\":34,\"z\":52.5},\"ball_rotation\":[0,0,0,1],\"frame\":{\"ball\":[0,0,0],\"owner\":null,\"energy\":[0.5,1],\"players\":[%s]}%s}"),
			*Players, Extra);
		const FTCHARToUTF8 Raw(*Text);
		FSimState State;
		FString Error;
		TestTrue(FString(TEXT("parsed ")) + Extra, FSimState::Parse(MakeArrayView(reinterpret_cast<const uint8*>(Raw.Get()), Raw.Length()), State, Error));
		return State;
	};
	using namespace FootBallNotes;
	FSimState State = Read(TEXT(",\"pair\":null"));
	TestEqual(TEXT("nothing without a model"), Pair(State, FString()).Num(), 0);
	TestEqual(TEXT("nothing without a dribbler"), Dribble(State), FString());
	TestEqual(TEXT("energy"), State.Energy[0], 0.5);
	TestEqual(TEXT("nobody has the ball"), Possession(State), FString(TEXT("無人持球")));
	TestEqual(TEXT("result"), Result(State), FString(TEXT("紅隊勝利")));
	State = Read(TEXT(",\"pair\":{\"on\":false,\"reason\":\"the model file is missing\",\"faults\":0,\"last\":null,\"runner\":null,\"airborne\":false,\"landing\":null}")
		TEXT(",\"dribble\":{\"on\":false,\"reason\":\"from another version\",\"faults\":0,\"last\":null,\"runner\":null}"));
	TArray<FString> Lines = Pair(State, FString());
	TestEqual(TEXT("two lines of trouble"), Lines.Num(), 2);
	TestEqual(TEXT("reason"), Lines.Last(), FString(TEXT("找不到模型檔")));
	TestTrue(TEXT("unknown reason"), Dribble(State).Contains(TEXT("版本不符")));
	State = Read(TEXT(",\"pair\":{\"on\":true,\"faults\":0,\"last\":{\"tick\":1,\"player\":8,\"kind\":\"serve\",\"choice\":64,\"ms\":1},\"runner\":9,\"airborne\":true,\"landing\":[1.5,-40,0.64]}")
		TEXT(",\"dribble\":{\"on\":true,\"faults\":0,\"last\":{\"tick\":1,\"player\":20,\"choice\":2,\"ms\":1},\"runner\":20}")
		TEXT(",\"contacts\":[{\"action\":\"header\",\"player\":12}],\"events\":[{\"tick\":4,\"kind\":\"goal\",\"team\":1,\"points\":2}]"));
	Lines = Pair(State, Who(State.Contacts[0].Player, 11));
	TestEqual(TEXT("service"), Lines[1], FString(TEXT("藍 9 號　0.35 秒後高吊傳遠柱")));
	TestEqual(TEXT("runner"), Lines[2], FString(TEXT("藍 10 號 已起跳　落點 0.6 秒後")));
	TestEqual(TEXT("header"), Lines[3], FString(TEXT("最近頭球　紅 2 號")));
	TestEqual(TEXT("landing"), *State.Pair.Landing, FVector(1.5, -40, 0.64));
	TestEqual(TEXT("dribble"), Dribble(State), FString(TEXT("AI 盤帶　紅 10 號　向前衝刺")));
	TestEqual(TEXT("goal"), News(State.Events[0]), FString(TEXT("紅隊　頭球進球 +2")));
	State.Pair.Kind = TEXT("finish");
	State.Pair.Choice = 17;
	TestEqual(TEXT("finish"), Pair(State, FString())[1], FString(TEXT("藍 9 號　延後搶點，頂給隊友")));
	State.Dribble.Choice = 99;
	TestTrue(TEXT("unknown choice"), Dribble(State).Contains(TEXT("？")));
	TestTrue(TEXT("quiet events"), News({4, TEXT("receive"), 0, 1}).IsEmpty());
	return true;
}

/** No text is cut off or leaves the picture, in any screen and at both sizes. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FLayoutTest, "FootBall.Live.Layout", Flags)
bool FLayoutTest::RunTest(const FString&)
{
	int32 Seen = 0;
	const auto Check = [&](const TSharedRef<SWidget>& Hud, const FString& Label, const TSet<FString>& Needed)
	{
		for (const FVector2f Size : {FVector2f(1280, 720), FVector2f(1920, 1080), FVector2f(1024, 768)})
		{
			// The engine scales the interface by the shorter side: 1 at 1080.
			const float Scale = FMath::Min(Size.X, Size.Y) / 1080.f;
			Hud->SlatePrepass(Scale);
			TSet<FString> Found;
			TFunction<void(const TSharedRef<SWidget>&, const FGeometry&)> Visit = [&](const TSharedRef<SWidget>& Item, const FGeometry& Area)
			{
				if (Item->GetType() == TEXT("STextBlock"))
				{
					const FString Text = StaticCastSharedRef<STextBlock>(Item)->GetText().ToString();
					if (!Text.IsEmpty())
					{
						++Seen;
						Found.Add(Text);
						const FVector2f Want(Item->GetDesiredSize()), Have(Area.GetLocalSize());
						const FSlateRect On = Area.GetLayoutBoundingRect();
						if (Want.X > Have.X + 0.6f || Want.Y > Have.Y + 0.6f)
						{
							AddError(FString::Printf(TEXT("%s at %.0f: '%s' needs %.0f x %.0f, has %.0f x %.0f"), *Label, Size.Y, *Text, Want.X, Want.Y, Have.X, Have.Y));
						}
						if (On.Left < -0.5f || On.Top < -0.5f || On.Right > Size.X + 0.5f || On.Bottom > Size.Y + 0.5f)
						{
							AddError(FString::Printf(TEXT("%s at %.0f: '%s' leaves the picture"), *Label, Size.Y, *Text));
						}
					}
				}
				FArrangedChildren Children(EVisibility::Visible);
				Item->ArrangeChildren(Area, Children);
				for (int32 I = 0; I < Children.Num(); ++I)
				{
					Visit(Children[I].Widget, Children[I].Geometry);
				}
			};
			Visit(Hud, FGeometry::MakeRoot(Size / Scale, FSlateLayoutTransform(Scale)));
			for (const FString& Text : Needed)
			{
				TestTrue(Label + TEXT(" shows ") + Text, Found.Contains(Text));
			}
		}
	};
	int32 Resumed = 0, Restarted = 0, Paused = 0, Left = 0;
	const TSharedRef<SLiveHud> Hud = SNew(SLiveHud)
		.OnResume_Lambda([&] { ++Resumed; }).OnRestart_Lambda([&] { ++Restarted; })
		.OnPause_Lambda([&] { ++Paused; }).OnLeave_Lambda([&] { ++Left; });
	const auto ClickAll = [&]
	{
		Hud->SlatePrepass(1.f);
		TArray<TSharedRef<SButton>> Buttons;
		TFunction<void(const TSharedRef<SWidget>&)> Visit = [&](const TSharedRef<SWidget>& Item)
		{
			if (Item->GetType() == TEXT("SButton"))
			{
				Buttons.Add(StaticCastSharedRef<SButton>(Item));
			}
			FChildren* Children = Item->GetChildren();
			for (int32 I = 0; I < Children->Num(); ++I)
			{
				if (Children->GetChildAt(I)->GetVisibility().IsVisible())
				{
					Visit(Children->GetChildAt(I));
				}
			}
		};
		Visit(Hud);
		for (const TSharedRef<SButton>& Button : Buttons)
		{
			Button->SimulateClick();
		}
		return Buttons.Num();
	};
	FSimState State = Kickoff();
	State.Seconds = 5999;
	State.Tick = 5999 * 120;
	State.Score[0] = State.Score[1] = 88;
	State.Selected = 10;
	State.Owner = 20;
	State.Pair.bPresent = State.Pair.bOn = State.Dribble.bPresent = State.Dribble.bOn = true;
	State.Pair.Player = 21;
	State.Pair.Kind = TEXT("serve");
	State.Pair.Choice = 36;
	State.Pair.Runner = 21;
	State.Pair.Landing = FVector(0., 0., 1.9);
	State.Dribble.Player = 21;
	State.Dribble.Choice = 2;
	Hud->TogglePlan();
	using FGuide = FootBallNotes::FGuide;
	for (const TCHAR* Kind : {TEXT("goal"), TEXT("punch"), TEXT("halftime"), TEXT("free_kick")})
	{
		State.Tick += 4;
		State.Events = {FSimEvent{State.Tick, Kind, 1, 2}};
		for (const FGuide::ETip Tip : {FGuide::ETip::Usual, FGuide::ETip::Cross, FGuide::ETip::Header})
		{
			for (const bool bPad : {false, true})
			{
				FGuide Guide;
				Guide.Tip = Tip;
				Hud->Show(State, Guide, 0.5, bPad);
				Check(Hud, TEXT("play"), {TEXT("藍隊 11 號"), TEXT("對手持球"), TEXT("蓄力"), FootBallNotes::Hint(Tip, bPad)});
			}
		}
		Hud->Advance(10.);
	}
	for (const TCHAR* Reason : {TEXT("the model file is missing"), TEXT("too many late or broken answers"), TEXT("needs 11 players a side and --composure"), TEXT("else")})
	{
		State.Pair.bOn = State.Dribble.bOn = false;
		State.Pair.Reason = State.Dribble.Reason = Reason;
		Hud->Show(State, FGuide(), 0., false);
		Check(Hud, TEXT("trouble"), {FootBallNotes::Dribble(State)});
	}
	TestTrue(TEXT("the mouse pauses"), ClickAll() == 1 && Paused == 1);
	Hud->Open(SLiveHud::EScreen::Loading);
	TestFalse(TEXT("nothing to press while loading"), Hud->HasButtons());
	Check(Hud, TEXT("loading"), {TEXT("正在準備比賽…")});
	Hud->Open(SLiveHud::EScreen::Paused);
	Check(Hud, TEXT("paused"), {TEXT("繼續比賽"), TEXT("重新開始"), TEXT("回首頁"), TEXT("頭球瞄準")});
	Hud->Press();
	Hud->Move(1);
	Hud->Press();
	TestTrue(TEXT("first resumes, second restarts"), Resumed == 1 && Restarted == 1);
	TestTrue(TEXT("the mouse reaches every button"), ClickAll() == 3 && Resumed == 2 && Restarted == 2 && Left == 1);
	Hud->Open(SLiveHud::EScreen::Finished);
	Check(Hud, TEXT("finished"), {TEXT("終場　·　平手"), TEXT("再踢一場")});
	Hud->Open(SLiveHud::EScreen::Failed, TEXT("找不到本機模擬器。請先建置 football-cli：C:/a/rather/long/folder/name/that/goes/on/target/release/football-cli.exe，然後重新開始比賽。"));
	Check(Hud, TEXT("failed"), {TEXT("無法繼續比賽")});
	Hud->Open(SLiveHud::EScreen::None);
	Check(Hud, TEXT("back"), {TEXT("藍隊 11 號")});
	// The practice: its own line, three touches with the longest words, a loose ball.
	Hud->Practice(ELiveWing::Left);
	State.Seconds = 20;
	State.Tick = 1200;
	State.Events.Reset();
	for (const TCHAR* Action : {TEXT("cross"), TEXT("header"), TEXT("parry")})
	{
		FSimContact& Touch = State.Contacts.AddDefaulted_GetRef();
		Touch.Player = 21;
		Touch.Tick = State.Tick;
		Touch.Action = Action;
		Touch.Before = Touch.After = 30.;
	}
	Hud->Show(State, FGuide(), 0., false);
	Check(Hud, TEXT("practice"), {TEXT("紅 11　傳中"), TEXT("紅 11　撲擋"), TEXT("108 → 108 km/h"), FootBallNotes::FDrill().Line(true, 0)});
	State.Contacts.Reset();
	State.Tick += 4;
	FSimPursuit& Loose = State.Pursuits.AddDefaulted_GetRef();
	Loose.Tick = State.Tick;
	Loose.Reaction = 30;
	Loose.Runners[0] = 10;
	Loose.Runners[1] = 21;
	Hud->Show(State, FGuide(), 0., false);
	Check(Hud, TEXT("loose ball"), {FString(TEXT("二點球反應　")) + FootBallNotes::Who(10, 11) + TEXT(" 250 ms　") + FootBallNotes::Who(21, 11) + TEXT(" 250 ms　R 重試")});
	Hud->Open(SLiveHud::EScreen::Paused);
	Check(Hud, TEXT("practice paused"), {TEXT("繼續練習"), TEXT("重新開始"), TEXT("回首頁")});
	Hud->Kept(TEXT("C:/Users/a-rather-long-name/AppData/Local/FootBall/Replays/live-1798761600-4294967295.json"));
	Hud->Open(SLiveHud::EScreen::Finished);
	Check(Hud, TEXT("practice finished"), {TEXT("練習結束"), TEXT("再練一次"), TEXT("回首頁")});

	FLiveSetup Setup;
	Setup.PairFile = Setup.DribbleFile = TEXT("C:/not/there.bin");
	int32 Played = 0, Quit = 0;
	const auto Page = [&] { return SNew(SHome).Setup(&Setup).OnPlay_Lambda([&] { ++Played; }).OnLeave_Lambda([&] { ++Quit; }); };
	TSharedRef<SHome> Home = Page();
	Check(Home, TEXT("home"), {TEXT("即時對戰"), TEXT("左路傳中"), TEXT("右路傳中"), TEXT("進階爭頂：關"), TEXT("後衛搶球：關"),
		TEXT("AI 傳中：關"), TEXT("AI 盤帶：關"), TEXT("離開遊戲")});
	Home->Press();
	TestTrue(TEXT("a match comes first"), Played == 1 && Setup.Wing == ELiveWing::None);
	Home->Move(1, 0);
	Home->Press();
	TestTrue(TEXT("then the left wing"), Played == 2 && Setup.Wing == ELiveWing::Left);
	Home->Move(1, 0);
	Home->Move(1, 0);
	Home->Press();
	TestTrue(TEXT("the right wing is the last of the row"), Played == 3 && Setup.Wing == ELiveWing::Right);
	Home->Move(0, 1);
	Home->Press();
	TestFalse(TEXT("no model, no switch"), Setup.bDribble || Setup.bPair);
	Check(Home, TEXT("home without models"), {TEXT("找不到模型檔，不能開啟。"), TEXT("AI 盤帶：關")});
	Home->Move(-1, 0);
	Home->Move(-1, 0);
	Home->Press();
	Check(Home, TEXT("home, squaring up"), {TEXT("進階爭頂：開"), TEXT("後衛搶球：開")});
	Home->Move(-1, 0);
	Home->Press();
	Check(Home, TEXT("home, off again"), {TEXT("進階爭頂：關"), TEXT("後衛搶球：關")});
	Home->Move(0, 1);
	Home->Press();
	TestTrue(TEXT("the last row leaves"), Quit == 1);
	Setup = FLiveSetup();
	Home = Page();
	Home->Move(0, 1);
	Home->Move(1, 0);
	Home->Press();
	TestTrue(TEXT("with a model the switch works"), Setup.bPair || Setup.bSquareUp);
	TestTrue(TEXT("texts were looked at"), Seen > 500);
	return true;
}

#endif
