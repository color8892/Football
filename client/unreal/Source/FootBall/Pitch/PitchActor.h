#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "PitchActor.generated.h"

class UDirectionalLightComponent;
class UProceduralMeshComponent;
class UStaticMeshComponent;
class USkyLightComponent;

/** Grass, lines, goals, light and sky. Built from the size the simulator gives. */
UCLASS(NotPlaceable)
class APitchActor : public AActor
{
	GENERATED_BODY()

public:
	APitchActor();
	/** Half the width and half the length in metres. */
	void Build(double HalfWidth, double HalfLength);
	/** Sunshine, or floodlights from the four corners under a dark sky. */
	void Light(bool bNight);

private:
	UPROPERTY()
	TObjectPtr<UProceduralMeshComponent> Lines;
	UPROPERTY()
	TObjectPtr<UDirectionalLightComponent> Sun;
	UPROPERTY()
	TObjectPtr<USkyLightComponent> Sky;
	/** Clouds, by day. */
	UPROPERTY()
	TObjectPtr<UStaticMeshComponent> Dome;
	UPROPERTY()
	TArray<TObjectPtr<UDirectionalLightComponent>> Floods;
};
