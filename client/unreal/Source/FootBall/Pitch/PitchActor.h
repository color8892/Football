#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "PitchActor.generated.h"

class UProceduralMeshComponent;

/** Grass, lines, goals, light and sky. Built from the size the simulator gives. */
UCLASS(NotPlaceable)
class APitchActor : public AActor
{
	GENERATED_BODY()

public:
	APitchActor();
	/** Half the width and half the length in metres. */
	void Build(double HalfWidth, double HalfLength);

private:
	UPROPERTY()
	TObjectPtr<UProceduralMeshComponent> Lines;
};
