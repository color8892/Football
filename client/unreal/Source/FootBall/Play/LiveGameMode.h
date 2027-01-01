#pragma once

#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "Play/LiveSetup.h"
#include "Sim/LiveSession.h"
#include "LiveGameMode.generated.h"

class AMatchView;
class SHome;
class SLiveHud;
enum class EInputDeviceConnectionState : uint8;

/**
 * The front page, and live matches and practice against the simulator.
 * Command line: what FLiveSetup reads, -MatchSeconds= -MatchSeed= -SimArgs="--composure"
 * -Play, -Wing=, -Commands=, -QuitAtEnd and the three above go straight to the pitch.
 * To look at a recorded case: -Commands=FILE.in.jsonl -Shots=DIR -ShotTicks=0,1628 -QuitAtEnd
 * 1628:15 takes that picture from close by player 15. With -Shots alone it is the front page after four seconds.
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
	/**
	 * R starts again, F2 changes the camera, F4 day and night, F3 shows what the models decide. In the practice a click
	 * of the left stick starts again and Tab changes the wing. False for any other key.
	 */
	bool Command(const FKey& Key);
	/** Keys for an open menu. False when there is none or the key means nothing in it. */
	bool Menu(const FKey& Key);
	void Hold(bool bNow);

private:
	void GoHome();
	void Begin();
	void Present(const FSimState& State);
	void Report() const;
	void Leave();
	void Activated(bool bActive);
	void Connected(EInputDeviceConnectionState State, FPlatformUserId User, FInputDeviceId Device);
	/** Draws the interface for the last state. */
	void Refresh();

	UPROPERTY()
	TObjectPtr<AMatchView> View;
	TSharedPtr<SLiveHud> Hud;
	/** Only while the front page is open. */
	TSharedPtr<SHome> Home;
	FLiveSetup Setup;
	/** Where this match is kept. Empty when it is not. */
	FString Replay;
	FLiveSession Session;
	bool bPaused = false;
	bool bEnded = false;
	/** A recorded or unattended match goes on behind other windows. */
	bool bUnattended = false;

	TArray<FString> Recorded;
	int32 NextRecorded = 0;
	/** In order, each with the player to look at or nobody. */
	TArray<TPair<int32, int32>> ShotTicks;
	FString ShotFolder;
	TArray<float> Pictures;
};
