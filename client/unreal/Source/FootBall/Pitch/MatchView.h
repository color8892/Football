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
	TArray<FVector> Spots;
	FLiveCamera Follow;
};
