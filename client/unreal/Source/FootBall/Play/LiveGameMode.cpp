#include "Play/LiveGameMode.h"

#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "Misc/CommandLine.h"
#include "Misc/FileHelper.h"
#include "Misc/Parse.h"
#include "Pitch/MatchView.h"
#include "Play/LiveController.h"
#include "UI/LiveOverlay.h"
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
			ShotTicks.Add(FCString::Atoi(*Tick));
		}
	}
	View = GetWorld()->SpawnActor<AMatchView>();
	if (APlayerController* Player = GetWorld()->GetFirstPlayerController())
	{
		Player->SetViewTarget(View);
		Player->SetInputMode(FInputModeGameOnly());
	}
	if (UGameViewportClient* Viewport = GetWorld()->GetGameViewport())
	{
		Overlay = SNew(SLiveOverlay);
		Viewport->AddViewportWidgetContent(Overlay.ToSharedRef());
	}
	if (FParse::Param(Line, TEXT("Overhead")))
	{
		View->ToggleCamera();
	}
	Begin();
}

void ALiveGameMode::EndPlay(const EEndPlayReason::Type Reason)
{
	Session.Stop();
	UGameViewportClient* Viewport = GetWorld()->GetGameViewport();
	if (Viewport && Overlay)
	{
		Viewport->RemoveViewportWidgetContent(Overlay.ToSharedRef());
	}
	Overlay.Reset();
	Super::EndPlay(Reason);
}

void ALiveGameMode::Begin()
{
	const TCHAR* Line = FCommandLine::Get();
	int32 Seconds = 120;
	int32 Seed = FMath::RandRange(1, 999999);
	FString Extra;
	FParse::Value(Line, TEXT("MatchSeconds="), Seconds);
	FParse::Value(Line, TEXT("MatchSeed="), Seed);
	FParse::Value(Line, TEXT("SimArgs="), Extra);
	NextRecorded = 0;
	Pictures.Reset();
	bPaused = bEnded = false;
	Overlay->Message(TEXT("正在開始比賽…"));
	UE_LOG(LogFootBall, Display, TEXT("New match: %d seconds, seed %d"), Seconds, Seed);
	Session.Start(FString::Printf(TEXT("--live --match 11 --seconds %d --seed %d --blue wide --red balanced %s"),
		Seconds, Seed, *Extra));
}

void ALiveGameMode::Command(const FKey& Key)
{
	if (Key == EKeys::R)
	{
		Begin();
	}
	else if (Key == EKeys::F2)
	{
		View->ToggleCamera();
		if (Session.HasState())
		{
			View->Show(Session.State());
		}
	}
	else if ((Key == EKeys::P || Key == EKeys::Escape) && Session.HasState() && !bEnded)
	{
		bPaused = !bPaused;
		UE_LOG(LogFootBall, Display, TEXT("%s at tick %d"), bPaused ? TEXT("Paused") : TEXT("Resumed"), Session.State().Tick);
		Overlay->Message(bPaused ? TEXT("暫停　按 P 繼續") : TEXT(""));
		if (ALiveController* Player = Cast<ALiveController>(GetWorld()->GetFirstPlayerController()))
		{
			Player->Pad.Reset();
		}
	}
}

void ALiveGameMode::Present(const FSimState& State)
{
	if (State.Tick == 0)
	{
		Overlay->Message(TEXT(""));
	}
	View->Show(State);
	if (!ShotFolder.IsEmpty() && ShotTicks.Contains(State.Tick))
	{
		FScreenshotRequest::RequestScreenshot(ShotFolder / FString::Printf(TEXT("%d.png"), State.Tick), true, false);
	}
}

void ALiveGameMode::Tick(float Delta)
{
	Super::Tick(Delta);
	ALiveController* Player = Cast<ALiveController>(GetWorld()->GetFirstPlayerController());
	if (bPaused || bEnded || !Player)
	{
		return;
	}
	if (Session.HasState())
	{
		Pictures.Add(Delta);
	}
	const auto Next = [this, Player]
	{
		const FString Live = Player->Pad.Sample(FLiveSession::Step);
		return Recorded.IsValidIndex(NextRecorded) ? Recorded[NextRecorded++] : Live;
	};
	if (!Session.Advance(Delta, Next, [this](const FSimState& State) { Present(State); }))
	{
		bEnded = true;
		UE_LOG(LogFootBall, Error, TEXT("Match stopped: %s"), *Session.Error());
		Overlay->Message(Session.Error() + TEXT("\n按 R 重新開始"));
	}
	else if (Session.IsDone())
	{
		bEnded = true;
		Session.Stop();
		Report();
		Overlay->Message(TEXT("比賽結束　按 R 再踢一場"));
	}
	Overlay->Show(Session.State(), Player->Pad.Charge());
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
