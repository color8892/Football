#pragma once

#include "Body/LiveAction.h"
#include "Body/LiveBody.h"
#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Play/LiveCamera.h"
#include "MatchView.generated.h"

struct FSimState;
class ACharacterSkin;
class APitchActor;
class ASimpleFigure;
class AStadiumActor;
class UCameraComponent;
class UProceduralMeshComponent;
class UStaticMeshComponent;
class UTextureRenderTarget2D;

/** Everything that moves, as of one state. Simulator axes. */
struct FMatchPicture
{
	int32 Tick = INDEX_NONE;
	TArray<FLivePose> Poses;
	TArray<bool> OnPitch;
	FVector Ball = FVector::ZeroVector;
	FQuat BallTurn = FQuat::Identity;
	FVector Lens = FVector::ZeroVector;
	double Pitch = 0;
	double FieldOfView = 90;
	double Width = 1;

	/** Between two states. Whoever jumps, as at the change of ends, is not moved across. */
	static FMatchPicture Between(const FMatchPicture& A, const FMatchPicture& B, double Alpha);
};

/** Shows one state of the match: pitch, players, ball, markers and camera. */
UCLASS(NotPlaceable)
class AMatchView : public AActor
{
	GENERATED_BODY()

public:
	AMatchView();
	void Show(const FSimState& State);
	/**
	 * With -Smooth the picture runs one state behind and moves from the last one to the
	 * newest: 30 states a second look like as many as the screen shows. Alpha is 0 to 1.
	 */
	void Glide(double Alpha);
	void ToggleCamera();
	/** Sunshine or floodlights. */
	void Light(bool bInNight);
	bool IsNight() const { return bNight; }
	/** Looks at one player from close by, to judge a movement. Nobody goes back to the match. */
	void Watch(int32 Player) { Watched = Player; }
	/** Rings for the player a model directs and for where the ball comes down. */
	void ShowPlan(bool bShown) { bPlan = bShown; }
	/** The empty stadium, behind the front page. */
	void Rest();
	const FLiveCamera& Lens() const { return Follow; }

private:
	void Build(const FSimState& State);
	void Draw(const FMatchPicture& Picture);

	UPROPERTY()
	TObjectPtr<UCameraComponent> Camera;
	UPROPERTY()
	TObjectPtr<APitchActor> Pitch;
	UPROPERTY()
	TObjectPtr<AStadiumActor> Stadium;
	UPROPERTY()
	TObjectPtr<UTextureRenderTarget2D> Digits;
	bool bNight = false;
	UPROPERTY()
	TArray<TObjectPtr<ACharacterSkin>> Skins;
	/** In place of the skins where there is no model. */
	UPROPERTY()
	TArray<TObjectPtr<ASimpleFigure>> Figures;
	TArray<FLiveBody> Bodies;
	FLiveActions Actions;
	FMatchPicture Last;
	FMatchPicture Newest;
	bool bSmooth = false;
	int32 Selected = INDEX_NONE;
	int32 Directed = INDEX_NONE;
	int32 Watched = INDEX_NONE;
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
	bool bResting = false;
	TArray<FVector> Spots;
	FLiveCamera Follow;
};
