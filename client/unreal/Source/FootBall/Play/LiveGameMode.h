#pragma once

#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "Sim/LiveSession.h"
#include "LiveGameMode.generated.h"

class AMatchView;
class SLiveOverlay;

/**
 * One live match against the simulator.
 * Command line: -MatchSeconds= -MatchSeed= -SimArgs="--aerial-ai 317"
 * To look at a recorded case: -Commands=FILE.in.jsonl -Shots=DIR -ShotTicks=0,1628 -QuitAtEnd
 */
UCLASS()
class ALiveGameMode : public AGameModeBase
{
	GENERATED_BODY()

public:
	ALiveGameMode();
	virtual void BeginPlay() override;
	virtual void EndPlay(const EEndPlayReason::Type Reason) override;
	virtual void Tick(float Delta) override;
	/** P or Esc pauses, R starts again, F2 changes the camera. */
	void Command(const FKey& Key);

private:
	void Begin();
	void Present(const FSimState& State);
	void Report() const;

	UPROPERTY()
	TObjectPtr<AMatchView> View;
	TSharedPtr<SLiveOverlay> Overlay;
	FLiveSession Session;
	bool bPaused = false;
	bool bEnded = false;

	TArray<FString> Recorded;
	int32 NextRecorded = 0;
	TSet<int32> ShotTicks;
	FString ShotFolder;
	TArray<float> Pictures;
};
