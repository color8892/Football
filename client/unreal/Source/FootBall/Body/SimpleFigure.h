#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "SimpleFigure.generated.h"

struct FSimPlayer;
class UStaticMeshComponent;

/** Joints of one player in simulator axes. Index 0 is the left side, 1 the right. */
struct FFigurePose
{
	FVector Head, Neck, Chest, Pelvis, Face, Across;
	FVector Shoulder[2], Elbow[2], Wrist[2], Hip[2], Knee[2], Ankle[2], Toe[2];

	/** Takes the solved joints where there are any and fills in the others. */
	static FFigurePose From(const FSimPlayer& Player);
	bool IsFinite() const;
};

/** A player made of plain shapes, until U3 brings the model. */
UCLASS(NotPlaceable)
class ASimpleFigure : public AActor
{
	GENERATED_BODY()

public:
	ASimpleFigure();
	void Dress(bool bBlue, bool bKeeper, int32 Number);
	void Show(const FFigurePose& Pose);

private:
	int32 Add(bool bBall, const FLinearColor& Color);
	void Bar(const FVector& From, const FVector& To, double Width, double Depth, const FVector& Forward);
	void Ball(const FVector& At, const FVector& Size, const FVector& Up, const FVector& Forward);

	UPROPERTY()
	TArray<TObjectPtr<UStaticMeshComponent>> Parts;
	int32 Next = 0;
};
