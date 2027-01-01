#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "StadiumActor.generated.h"

class UInstancedStaticMeshComponent;
class UMaterialInstanceDynamic;
class UProceduralMeshComponent;
class UTextureRenderTarget2D;

/**
 * Stands, crowd and advertising boards around the pitch, all made from code. They move
 * with the clock of the match only: a pause stops them.
 *
 * The camera always looks up the screen, so there is no stand behind it.
 */
UCLASS(NotPlaceable)
class AStadiumActor : public AActor
{
	GENERATED_BODY()

public:
	AStadiumActor();
	/** Half the width and half the length of the pitch in metres. */
	void Build(double HalfWidth, double HalfLength);
	/** Seconds of the match, and the goals of blue and red. */
	void Show(double Clock, int32 Blue, int32 Red);
	void Light(bool bNight);
	int32 Spectators() const;

private:
	void Stand(int32 Side, FRandomStream& Dice);
	void Boards();
	/** The start and the end of one side this far behind the first row, and the way out. Simulator axes. */
	void Edge(int32 Side, double Far, FVector& From, FVector& To, FVector& Out) const;

	double Wide = 0;
	double Deep = 0;
	int32 Goals[2] = {};
	double Since[2] = {-100., -100.};
	UPROPERTY()
	TObjectPtr<UStaticMesh> Person;
	UPROPERTY()
	TArray<TObjectPtr<UInstancedStaticMeshComponent>> Crowds;
	UPROPERTY()
	TObjectPtr<UMaterialInstanceDynamic> Fans;
	UPROPERTY()
	TObjectPtr<UMaterialInstanceDynamic> Leds;
	UPROPERTY()
	TObjectPtr<UMaterialInstanceDynamic> Walls;
	UPROPERTY()
	TObjectPtr<UTextureRenderTarget2D> Words;
};
