#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Play/LiveCamera.h"
#include "MatchView.generated.h"

struct FSimState;
class APitchActor;
class ASimpleFigure;
class UCameraComponent;
class UProceduralMeshComponent;
class UStaticMeshComponent;

/** Shows one state of the match: pitch, players, ball, markers and camera. */
UCLASS(NotPlaceable)
class AMatchView : public AActor
{
	GENERATED_BODY()

public:
	AMatchView();
	void Show(const FSimState& State);
	void ToggleCamera();
	/** Rings for the player a model directs and for where the ball comes down. */
	void ShowPlan(bool bShown) { bPlan = bShown; }
	const FLiveCamera& Lens() const { return Follow; }

private:
	void Build(const FSimState& State);
	void Aim();

	UPROPERTY()
	TObjectPtr<UCameraComponent> Camera;
	UPROPERTY()
	TObjectPtr<APitchActor> Pitch;
	UPROPERTY()
	TArray<TObjectPtr<ASimpleFigure>> Figures;
	/** The ball and the twelve dark spots that make its turning visible. */
	UPROPERTY()
	TArray<TObjectPtr<UStaticMeshComponent>> Ball;
	UPROPERTY()
	TObjectPtr<UProceduralMeshComponent> Marker;
	UPROPERTY()
	TObjectPtr<UStaticMeshComponent> Landing;
	UPROPERTY()
	TObjectPtr<UProceduralMeshComponent> Runner;
	UPROPERTY()
	TObjectPtr<UProceduralMeshComponent> Meeting;
	bool bPlan = false;
	TArray<FVector> Spots;
	FLiveCamera Follow;
};
