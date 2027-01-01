#include "Pitch/MatchView.h"

#include "Body/SimpleFigure.h"
#include "Camera/CameraComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "Pitch/PitchActor.h"
#include "Pitch/Shapes.h"
#include "ProceduralMeshComponent.h"
#include "Sim/Coords.h"
#include "Sim/SimState.h"

AMatchView::AMatchView()
{
	PrimaryActorTick.bCanEverTick = false;
	RootComponent = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	Camera = CreateDefaultSubobject<UCameraComponent>(TEXT("Camera"));
	Camera->SetupAttachment(RootComponent);
	// The field of view is the width of the picture, whatever its shape.
	Camera->SetAspectRatioAxisConstraint(AspectRatio_MaintainXFOV);
	// A match has one light. Exposure must not pump when the camera turns to the sky.
	FPostProcessSettings& Post = Camera->PostProcessSettings;
	Post.bOverride_AutoExposureMinBrightness = true;
	Post.bOverride_AutoExposureMaxBrightness = true;
	Post.AutoExposureMinBrightness = 1.f;
	Post.AutoExposureMaxBrightness = 1.f;
	Post.bOverride_AutoExposureBias = true;
	Post.AutoExposureBias = -0.7f;
	Post.bOverride_MotionBlurAmount = true;
	Post.MotionBlurAmount = 0.f;
}

void AMatchView::Build(const FSimState& State)
{
	Pitch = GetWorld()->SpawnActor<APitchActor>();
	Pitch->Build(State.HalfWidth, State.HalfLength);
	for (int32 I = 0; I < State.Players.Num(); ++I)
	{
		ASimpleFigure* Figure = GetWorld()->SpawnActor<ASimpleFigure>();
		const int32 Number = I % State.TeamSize;
		Figure->Dress(I < State.TeamSize, Number == 0, Number);
		Figures.Add(Figure);
	}
	using FootBallShapes::Hex;
	Ball.Add(FootBallShapes::Add(*this, FootBallShapes::Sphere(), Hex(TEXT("f6f4ea"))));
	const double Golden = (1. + FMath::Sqrt(5.)) / 2.;
	for (const double A : {-1., 1.})
	{
		for (const double B : {-Golden, Golden})
		{
			Spots.Append({FVector(0., A, B), FVector(A, B, 0.), FVector(B, 0., A)});
		}
	}
	for (FVector& Spot : Spots)
	{
		Spot.Normalize();
		Ball.Add(FootBallShapes::Add(*this, FootBallShapes::Sphere(), Hex(TEXT("10182a")), false));
	}
	Marker = FootBallShapes::Ring(*this, 0.55, 0.66, Hex(TEXT("c6ff4a")));
	Runner = FootBallShapes::Ring(*this, 0.72, 0.84, Hex(TEXT("ffc15c")));
	Meeting = FootBallShapes::Ring(*this, 0.3, 0.42, Hex(TEXT("ffc15c")));
	Landing = FootBallShapes::Add(*this, FootBallShapes::Cylinder(), Hex(TEXT("1c3a12")), false);
}

void AMatchView::ToggleCamera()
{
	Follow.Use(Follow.View() == FLiveCamera::EView::Broadcast ? FLiveCamera::EView::Overhead : FLiveCamera::EView::Broadcast);
}

void AMatchView::Show(const FSimState& State)
{
	using namespace FootBallCoords;
	if (!Pitch)
	{
		Build(State);
	}
	for (int32 I = 0; I < Figures.Num(); ++I)
	{
		const FSimPlayer& Player = State.Players[I];
		// Players who are off wait far outside.
		const bool bOnPitch = FMath::Abs(Player.Points[2].X) < State.HalfWidth + 6.;
		Figures[I]->SetActorHiddenInGame(!bOnPitch);
		if (bOnPitch)
		{
			Figures[I]->Show(FFigurePose::From(Player));
		}
	}
	const FQuat Turn = Rotation(State.BallRotation);
	const FVector Centre = Position(State.Ball);
	Ball[0]->SetWorldTransform(FTransform(Turn, Centre, FVector(0.22)));
	for (int32 I = 0; I < Spots.Num(); ++I)
	{
		const FVector Out = Turn.RotateVector(Direction(Spots[I]));
		Ball[I + 1]->SetWorldTransform(FTransform(FRotationMatrix::MakeFromZ(Out).ToQuat(),
			Centre + Out * 10.2, FVector(0.075, 0.075, 0.022)));
	}
	// Under a high ball the spot shows where it is over the grass.
	Landing->SetVisibility(State.Ball.Y > 0.55);
	Landing->SetWorldTransform(FTransform(FQuat::Identity,
		Position(FVector(State.Ball.X, 0.012, State.Ball.Z)), FVector(0.34, 0.34, 0.005)));
	const bool bSelected = State.Players.IsValidIndex(State.Selected);
	Marker->SetVisibility(bSelected);
	if (bSelected)
	{
		const FVector At = State.Players[State.Selected].Points[2];
		Marker->SetWorldLocation(Position(FVector(At.X, 0.02, At.Z)));
	}
	const FSimAdvice& Advice = State.Pair;
	const bool bPlanned = bPlan && Advice.bPresent && Advice.bOn;
	Runner->SetVisibility(bPlanned && State.Players.IsValidIndex(Advice.Runner));
	if (Runner->IsVisible())
	{
		const FVector At = State.Players[Advice.Runner].Points[2];
		Runner->SetWorldLocation(Position(FVector(At.X, 0.022, At.Z)));
	}
	Meeting->SetVisibility(bPlanned && Advice.Landing.IsSet());
	if (Meeting->IsVisible())
	{
		Meeting->SetWorldLocation(Position(FVector(Advice.Landing->X, 0.024, Advice.Landing->Y)));
	}

	FVector2D Size(16., 9.);
	if (const UGameViewportClient* Viewport = GetWorld()->GetGameViewport())
	{
		Viewport->GetViewportSize(Size);
	}
	Follow.Update(State, Size.Y > 0. ? Size.X / Size.Y : 16. / 9.);
	Aim();
}

void AMatchView::Aim()
{
	const bool bFlat = Follow.View() == FLiveCamera::EView::Overhead;
	Camera->SetProjectionMode(bFlat ? ECameraProjectionMode::Orthographic : ECameraProjectionMode::Perspective);
	Camera->SetFieldOfView(Follow.FieldOfView());
	Camera->SetOrthoWidth(Follow.Width() * 100.);
	Camera->SetWorldLocationAndRotation(FootBallCoords::Position(Follow.Location()), FRotator(-Follow.Pitch(), 0., 0.));
}
