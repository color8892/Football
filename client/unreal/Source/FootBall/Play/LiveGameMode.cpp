#include "Play/LiveGameMode.h"

#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "Framework/Application/SlateApplication.h"
#include "GenericPlatform/GenericPlatformInputDeviceMapper.h"
#include "HAL/FileManager.h"
#include "Kismet/KismetSystemLibrary.h"
#include "Misc/CommandLine.h"
#include "Misc/FileHelper.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"
#include "Pitch/MatchView.h"
#include "Play/LiveController.h"
#include "Play/Quality.h"
#include "TimerManager.h"
#include "UI/Home.h"
#include "UI/LiveHud.h"
#include "UnrealClient.h"

DEFINE_LOG_CATEGORY_STATIC(LogFootBall, Log, All);

ALiveGameMode::ALiveGameMode()
{
	PrimaryActorTick.bCanEverTick = true;
	PlayerControllerClass = ALiveController::StaticClass();
	DefaultPawnClass = nullptr;
}

void ALiveGameMode::BeginPlay()
{
	Super::BeginPlay();
	const TCHAR* Line = FCommandLine::Get();
	FString Value;
	if (FParse::Value(Line, TEXT("Commands="), Value))
	{
		FFileHelper::LoadFileToStringArray(Recorded, *Value);
	}
	FParse::Value(Line, TEXT("Shots="), ShotFolder);
	if (FParse::Value(Line, TEXT("ShotTicks="), Value, false))
	{
		TArray<FString> Ticks;
		Value.ParseIntoArray(Ticks, TEXT(","));
		for (const FString& Tick : Ticks)
		{
			FString Player;
			const bool bNear = Tick.Split(TEXT(":"), nullptr, &Player);
			ShotTicks.Emplace(FCString::Atoi(*Tick), bNear ? FCString::Atoi(*Player) : INDEX_NONE);
		}
	}
	const FootBallQuality::ELevel Level = FootBallQuality::Chosen(Line);
	FootBallQuality::Apply(Level);
	UE_LOG(LogFootBall, Display, TEXT("Picture quality: %s"), FootBallQuality::Name(Level));
	View = GetWorld()->SpawnActor<AMatchView>();
	View->Light(FParse::Param(Line, TEXT("Night")));
	if (APlayerController* Player = GetWorld()->GetFirstPlayerController())
	{
		Player->SetViewTarget(View);
		// The first gives the keyboard to the picture, the second frees the mouse for the buttons.
		Player->SetInputMode(FInputModeGameOnly());
		Player->SetInputMode(FInputModeGameAndUI().SetHideCursorDuringCapture(false));
		Player->SetShowMouseCursor(true);
	}
	if (UGameViewportClient* Viewport = GetWorld()->GetGameViewport())
	{
		Hud = SNew(SLiveHud)
			.OnPause(FSimpleDelegate::CreateUObject(this, &ALiveGameMode::Hold, true))
			.OnResume(FSimpleDelegate::CreateUObject(this, &ALiveGameMode::Hold, false))
			.OnRestart(FSimpleDelegate::CreateUObject(this, &ALiveGameMode::Begin))
			.OnLeave(FSimpleDelegate::CreateUObject(this, &ALiveGameMode::GoHome));
		Viewport->AddViewportWidgetContent(Hud.ToSharedRef());
	}
	if (FParse::Param(Line, TEXT("Overhead")))
	{
		View->ToggleCamera();
	}
	bUnattended = !Recorded.IsEmpty() || FParse::Param(Line, TEXT("QuitAtEnd"));
	if (FSlateApplication::IsInitialized())
	{
		FSlateApplication::Get().OnApplicationActivationStateChanged().AddUObject(this, &ALiveGameMode::Activated);
	}
	IPlatformInputDeviceMapper::Get().GetOnInputDeviceConnectionChange().AddUObject(this, &ALiveGameMode::Connected);
	Setup.Read(Line);
	bool bDirect = bUnattended || Setup.Wing != ELiveWing::None || FParse::Param(Line, TEXT("Play"));
	for (const TCHAR* Word : {TEXT("MatchSeconds="), TEXT("MatchSeed="), TEXT("SimArgs=")})
	{
		bDirect |= FParse::Value(Line, Word, Value);
	}
	bDirect ? Begin() : GoHome();
}

void ALiveGameMode::EndPlay(const EEndPlayReason::Type Reason)
{
	if (FSlateApplication::IsInitialized())
	{
		FSlateApplication::Get().OnApplicationActivationStateChanged().RemoveAll(this);
	}
	IPlatformInputDeviceMapper::Get().GetOnInputDeviceConnectionChange().RemoveAll(this);
	Session.Stop();
	UGameViewportClient* Viewport = GetWorld()->GetGameViewport();
	if (Viewport && Hud)
	{
		Viewport->RemoveViewportWidgetContent(Hud.ToSharedRef());
		if (Home)
		{
			Viewport->RemoveViewportWidgetContent(Home.ToSharedRef());
		}
	}
	Home.Reset();
	Hud.Reset();
	Super::EndPlay(Reason);
}

void ALiveGameMode::GoHome()
{
	UGameViewportClient* Viewport = GetWorld()->GetGameViewport();
	if (Home || !Viewport)
	{
		return;
	}
	Session.Stop();
	bPaused = bEnded = false;
	Hud->Open(SLiveHud::EScreen::None);
	Hud->SetVisibility(EVisibility::Collapsed);
	View->Watch(INDEX_NONE);
	View->Rest();
	Home = SNew(SHome)
		.Setup(&Setup)
		.OnPlay(FSimpleDelegate::CreateUObject(this, &ALiveGameMode::Begin))
		.OnLeave(FSimpleDelegate::CreateUObject(this, &ALiveGameMode::Leave));
	Viewport->AddViewportWidgetContent(Home.ToSharedRef(), 1);
	UE_LOG(LogFootBall, Display, TEXT("Front page"));
	if (!ShotFolder.IsEmpty())
	{
		FTimerHandle Once;
		GetWorldTimerManager().SetTimer(Once, FTimerDelegate::CreateLambda([File = ShotFolder / TEXT("home.png")]
		{
			FScreenshotRequest::RequestScreenshot(File, true, false);
		}), 4.f, false);
	}
}

void ALiveGameMode::Begin()
{
	const TCHAR* Line = FCommandLine::Get();
	const bool bPractice = Setup.Wing != ELiveWing::None;
	if (Home)
	{
		GetWorld()->GetGameViewport()->RemoveViewportWidgetContent(Home.ToSharedRef());
		Home.Reset();
		Hud->SetVisibility(EVisibility::SelfHitTestInvisible);
	}
	int32 Seconds = Setup.Seconds();
	// The same start every time in the practice, so that two tries compare.
	int32 Seed = bPractice ? 0 : FMath::RandRange(1, 999999);
	FString Extra;
	FParse::Value(Line, TEXT("MatchSeconds="), Seconds);
	FParse::Value(Line, TEXT("MatchSeed="), Seed);
	FParse::Value(Line, TEXT("SimArgs="), Extra);
	NextRecorded = 0;
	Pictures.Reset();
	bPaused = bEnded = false;
	if (ALiveController* Player = Cast<ALiveController>(GetWorld()->GetFirstPlayerController()))
	{
		Player->Pad.Reset();
	}
	Replay.Reset();
	// Recorded commands and special arguments are for tests.
	if (Recorded.IsEmpty() && Extra.IsEmpty() && IFileManager::Get().MakeDirectory(*FLiveSetup::ReplayFolder(), true))
	{
		Replay = FLiveSetup::ReplayFolder() / FLiveSetup::ReplayName();
	}
	Hud->Practice(Setup.Wing);
	Hud->Open(SLiveHud::EScreen::Loading);
	const FString Arguments = Setup.Arguments(Seconds, Seed, Replay) + (Extra.IsEmpty() ? FString() : TEXT(" ") + Extra);
	UE_LOG(LogFootBall, Display, TEXT("New match: %s"), *Arguments);
	Session.Start(Arguments);
}

bool ALiveGameMode::Command(const FKey& Key)
{
	if (Key == EKeys::F4)
	{
		View->Light(!View->IsNight());
		return true;
	}
	if (Home)
	{
		return false;
	}
	const bool bPractice = Setup.Wing != ELiveWing::None;
	if (Key == EKeys::R || (bPractice && Key == EKeys::Gamepad_LeftThumbstick))
	{
		Begin();
	}
	else if (bPractice && Key == EKeys::Tab)
	{
		Setup.SwapWing();
		Begin();
	}
	else if (Key == EKeys::F2)
	{
		View->ToggleCamera();
		if (Session.HasState())
		{
			View->Show(Session.State());
			Refresh();
		}
	}
	else if (Key == EKeys::F3)
	{
		View->ShowPlan(Hud->TogglePlan());
		if (Session.HasState())
		{
			View->Show(Session.State());
			Refresh();
		}
	}
	else
	{
		return false;
	}
	return true;
}

bool ALiveGameMode::Menu(const FKey& Key)
{
	const auto One = [&Key](const FKey& A, const FKey& B, const FKey& C, const FKey& D) { return Key == A || Key == B || Key == C || Key == D; };
	const int32 Right = One(EKeys::Right, EKeys::D, EKeys::Gamepad_DPad_Right, EKeys::Gamepad_LeftStick_Right)
		- One(EKeys::Left, EKeys::A, EKeys::Gamepad_DPad_Left, EKeys::Gamepad_LeftStick_Left);
	const bool bPress = Key == EKeys::Enter || Key == EKeys::SpaceBar || Key == EKeys::Gamepad_FaceButton_Bottom;
	if (Home)
	{
		const int32 Down = One(EKeys::Down, EKeys::S, EKeys::Gamepad_DPad_Down, EKeys::Gamepad_LeftStick_Down)
			- One(EKeys::Up, EKeys::W, EKeys::Gamepad_DPad_Up, EKeys::Gamepad_LeftStick_Up);
		if (bPress)
		{
			// Starting a match closes the page.
			const TSharedRef<SHome> Page = Home.ToSharedRef();
			Page->Press();
		}
		else if (Right || Down)
		{
			Home->Move(Right, Down);
		}
		return bPress || Right || Down;
	}
	if (!Hud || !Hud->HasButtons())
	{
		return false;
	}
	if (Right)
	{
		Hud->Move(Right);
	}
	else if (bPress)
	{
		Hud->Press();
	}
	else if (Key == EKeys::P || Key == EKeys::Escape || Key == EKeys::Gamepad_Special_Right)
	{
		Hold(false);
	}
	else
	{
		return false;
	}
	return true;
}

void ALiveGameMode::Hold(bool bNow)
{
	if (bNow == bPaused || bEnded || Home || !Session.HasState())
	{
		return;
	}
	bPaused = bNow;
	UE_LOG(LogFootBall, Display, TEXT("%s at tick %d"), bPaused ? TEXT("Paused") : TEXT("Resumed"), Session.State().Tick);
	Hud->Open(bPaused ? SLiveHud::EScreen::Paused : SLiveHud::EScreen::None);
	if (ALiveController* Player = Cast<ALiveController>(GetWorld()->GetFirstPlayerController()))
	{
		Player->Pad.Reset();
	}
}

void ALiveGameMode::Leave()
{
	UKismetSystemLibrary::QuitGame(this, GetWorld()->GetFirstPlayerController(), EQuitPreference::Quit, false);
}

void ALiveGameMode::Activated(bool bActive)
{
	if (!bActive && !bUnattended)
	{
		Hold(true);
	}
}

void ALiveGameMode::Connected(EInputDeviceConnectionState State, FPlatformUserId, FInputDeviceId Device)
{
	ALiveController* Player = Cast<ALiveController>(GetWorld()->GetFirstPlayerController());
	if (Player && State == EInputDeviceConnectionState::Disconnected)
	{
		Player->Pad.Disconnect(Device.GetId());
		Player->bPad = false;
	}
}

void ALiveGameMode::Refresh()
{
	if (const ALiveController* Player = Cast<ALiveController>(GetWorld()->GetFirstPlayerController()))
	{
		Hud->Show(Session.State(), FootBallNotes::Guide(Session.State(), View->Lens()), Player->Pad.Charge(), Player->bPad);
	}
}

void ALiveGameMode::Present(const FSimState& State)
{
	if (State.Tick == 0)
	{
		Hud->Open(SLiveHud::EScreen::None);
	}
	const TPair<int32, int32>* Shot = ShotTicks.FindByPredicate([&](const TPair<int32, int32>& S) { return S.Key >= State.Tick; });
	View->Watch(Shot ? Shot->Value : INDEX_NONE);
	View->Show(State);
	Refresh();
	if (!ShotFolder.IsEmpty() && Shot && Shot->Key == State.Tick)
	{
		FScreenshotRequest::RequestScreenshot(ShotFolder / FString::Printf(TEXT("%d.png"), State.Tick), true, false);
	}
}

void ALiveGameMode::Tick(float Delta)
{
	Super::Tick(Delta);
	ALiveController* Player = Cast<ALiveController>(GetWorld()->GetFirstPlayerController());
	if (!Player)
	{
		return;
	}
	const bool bPause = Player->Pad.TakePause();
	if (Player->Pad.TakeBack())
	{
		GoHome();
	}
	else if (bPause)
	{
		Hold(true);
	}
	if (Home || bPaused || bEnded)
	{
		return;
	}
	Hud->Advance(Delta);
	if (Session.HasState())
	{
		Pictures.Add(Delta);
	}
	const auto Next = [this, Player]
	{
		// The defence waits until the player has looked around and moves.
		if (Setup.Wing != ELiveWing::None && Recorded.IsEmpty() && Session.State().Tick == 0 && Player->Pad.IsIdle())
		{
			return FString();
		}
		const FString Live = Player->Pad.Sample(FLiveSession::Step);
		return Recorded.IsValidIndex(NextRecorded) ? Recorded[NextRecorded++] : Live;
	};
	const bool bGoesOn = Session.Advance(Delta, Next, [this](const FSimState& State) { Present(State); });
	View->Glide(Session.IsDone() ? 1. : Session.Progress());
	if (!bGoesOn)
	{
		bEnded = true;
		UE_LOG(LogFootBall, Error, TEXT("Match stopped: %s"), *Session.Error());
		Hud->Open(SLiveHud::EScreen::Failed, Session.Error());
	}
	else if (Session.IsDone())
	{
		bEnded = true;
		Session.Stop();
		Report();
		const bool bKept = !Replay.IsEmpty() && FPaths::FileExists(Replay);
		if (bKept)
		{
			UE_LOG(LogFootBall, Display, TEXT("Replay kept in %s"), *Replay);
		}
		Hud->Kept(bKept ? Replay : FString());
		Hud->Open(SLiveHud::EScreen::Finished);
	}
	if (bEnded && FParse::Param(FCommandLine::Get(), TEXT("QuitAtEnd")))
	{
		FPlatformMisc::RequestExit(false);
	}
}

/** Picture times of the match. The first two seconds still compile and load. */
void ALiveGameMode::Report() const
{
	TArray<float> Times;
	double Sum = 0, Clock = 0;
	for (const float Time : Pictures)
	{
		Clock += Time;
		if (Clock > 2.)
		{
			Times.Add(Time);
			Sum += Time;
		}
	}
	if (Times.IsEmpty())
	{
		return;
	}
	Times.Sort(TGreater<float>());
	const int32 Slow = FMath::Max(1, Times.Num() / 100);
	double Worst = 0;
	for (int32 I = 0; I < Slow; ++I)
	{
		Worst += Times[I];
	}
	UE_LOG(LogFootBall, Display, TEXT("Match finished: %d:%d at tick %d. %d pictures, %.1f FPS, 1%% low %.1f FPS"),
		Session.State().Score[0], Session.State().Score[1], Session.State().Tick, Times.Num(), Times.Num() / Sum, Slow / Worst);
}
