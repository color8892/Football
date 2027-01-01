#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "SimpleFigure.generated.h"

struct FLivePose;
class UStaticMeshComponent;

/** A player made of plain shapes, for whoever has no character model. */
UCLASS(NotPlaceable)
class ASimpleFigure : public AActor
{
	GENERATED_BODY()

public:
	ASimpleFigure();
	void Dress(bool bBlue, bool bKeeper, int32 Number);
	void Show(const FLivePose& Pose);

private:
	int32 Add(bool bBall, const FLinearColor& Color);
	void Bar(const FVector& From, const FVector& To, double Width, double Depth, const FVector& Forward);
	void Ball(const FVector& At, const FVector& Size, const FVector& Up, const FVector& Forward);

	UPROPERTY()
	TArray<TObjectPtr<UStaticMeshComponent>> Parts;
	int32 Next = 0;
};
