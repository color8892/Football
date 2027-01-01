#include "Pitch/MatchView.h"

#include "Body/CharacterSkin.h"
#include "Body/SimpleFigure.h"
#include "Camera/CameraComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/GameViewportClient.h"
#include "Engine/TextureRenderTarget2D.h"
#include "Engine/World.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "Pitch/PitchActor.h"
#include "Pitch/Shapes.h"
#include "Pitch/StadiumActor.h"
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
	bSmooth = FParse::Param(FCommandLine::Get(), TEXT("Smooth"));
	Pitch = GetWorld()->SpawnActor<APitchActor>();
	Pitch->Build(State.HalfWidth, State.HalfLength);
	if (!FParse::Param(FCommandLine::Get(), TEXT("NoStadium")))
	{
		Stadium = GetWorld()->SpawnActor<AStadiumActor>();
		Stadium->Build(State.HalfWidth, State.HalfLength);
	}
	Light(bNight);
	TArray<FootBallShapes::FLabel> Numbers;
	for (int32 I = 0; I < 10; ++I)
	{
		Numbers.Add({FString::FromInt(I), FLinearColor::Black, FLinearColor::White});
	}
	Digits = FootBallShapes::Print(*this, Numbers, FIntPoint(1280, 160), 104);
	USkeletalMesh* Model = ACharacterSkin::Model();
	for (int32 I = 0; I < State.Players.Num(); ++I)
	{
		const bool bBlue = I < State.TeamSize;
		const int32 Number = I % State.TeamSize;
		// Strides are recorded for outfield players only.
		Bodies.Emplace(Number ? FMotionBank::Default() : nullptr);
		if (Model)
		{
			ACharacterSkin* Skin = GetWorld()->SpawnActor<ACharacterSkin>();
			Skin->Dress(*Model, bBlue, Number == 0, Number, Digits);
			Skins.Add(Skin);
		}
		else
		{
			ASimpleFigure* Figure = GetWorld()->SpawnActor<ASimpleFigure>();
			Figure->Dress(bBlue, Number == 0, Number);
			Figures.Add(Figure);
		}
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

void AMatchView::Light(bool bInNight)
{
	bNight = bInNight;
	if (Pitch)
	{
		Pitch->Light(bNight);
	}
	if (Stadium)
	{
		Stadium->Light(bNight);
	}
}

void AMatchView::ToggleCamera()
{
	Follow.Use(Follow.View() == FLiveCamera::EView::Broadcast ? FLiveCamera::EView::Overhead : FLiveCamera::EView::Broadcast);
}

FMatchPicture FMatchPicture::Between(const FMatchPicture& A, const FMatchPicture& B, double Alpha)
{
	FMatchPicture Out = B;
	if (A.Tick == INDEX_NONE || A.Tick >= B.Tick || A.Poses.Num() != B.Poses.Num())
	{
		return Out;
	}
	for (int32 I = 0; I < Out.Poses.Num(); ++I)
	{
		FLivePose& Pose = Out.Poses[I];
		const FLivePose& From = A.Poses[I];
		// Nobody covers a metre in a thirtieth of a second.
		if (!A.OnPitch[I] || !B.OnPitch[I] || FVector::Dist(From.At[0], Pose.At[0]) > 1.)
		{
			continue;
		}
		for (int32 J = 0; J < FLivePose::Count; ++J)
		{
			Pose.At[J] = FMath::Lerp(From.At[J], Pose.At[J], Alpha);
			Pose.Axes[J] = FAxes::From(FQuat::Slerp(From.Axes[J].ToQuat(), Pose.Axes[J].ToQuat(), Alpha));
		}
		Pose.Face = FMath::Lerp(From.Face, Pose.Face, Alpha).GetSafeNormal(UE_SMALL_NUMBER, Pose.Face);
		Pose.Palms[0] = FMath::Lerp(From.Palms[0], Pose.Palms[0], Alpha);
		Pose.Palms[1] = FMath::Lerp(From.Palms[1], Pose.Palms[1], Alpha);
	}
	if (FVector::Dist(A.Ball, B.Ball) < 3.)
	{
		Out.Ball = FMath::Lerp(A.Ball, B.Ball, Alpha);
		Out.BallTurn = FQuat::Slerp(A.BallTurn, B.BallTurn, Alpha);
	}
	if (FVector::Dist(A.Lens, B.Lens) < 3.)
	{
		Out.Lens = FMath::Lerp(A.Lens, B.Lens, Alpha);
		Out.Pitch = FMath::Lerp(A.Pitch, B.Pitch, Alpha);
		Out.FieldOfView = FMath::Lerp(A.FieldOfView, B.FieldOfView, Alpha);
		Out.Width = FMath::Lerp(A.Width, B.Width, Alpha);
	}
	return Out;
}

void AMatchView::Show(const FSimState& State)
{
	if (!Pitch)
	{
		Build(State);
	}
	FMatchPicture Next;
	Next.Tick = State.Tick;
	Next.Ball = State.Ball;
	Next.BallTurn = State.BallRotation;
	Actions.Update(State);
	if (Stadium)
	{
		Stadium->Show(State.Tick / 120., State.Score[0], State.Score[1]);
	}
	for (int32 I = 0; I < Bodies.Num(); ++I)
	{
		const FSimPlayer& Player = State.Players[I];
		// Players who are off wait far outside.
		const bool bOnPitch = FMath::Abs(Player.Points[2].X) < State.HalfWidth + 6.;
		Next.OnPitch.Add(bOnPitch);
		Next.Poses.Add(bOnPitch ? Actions.Apply(Bodies[I].Stream(Player, State.Tick), Player, I) : Bodies[I].Pose());
	}
	Selected = State.Players.IsValidIndex(State.Selected) ? State.Selected : INDEX_NONE;
	const FSimAdvice& Advice = State.Pair;
	const bool bPlanned = bPlan && Advice.bPresent && Advice.bOn;
	Directed = bPlanned && State.Players.IsValidIndex(Advice.Runner) ? Advice.Runner : INDEX_NONE;
	Marker->SetVisibility(Selected != INDEX_NONE);
	Runner->SetVisibility(Directed != INDEX_NONE);
	Meeting->SetVisibility(bPlanned && Advice.Landing.IsSet());
	if (Meeting->IsVisible())
	{
		Meeting->SetWorldLocation(FootBallCoords::Position(FVector(Advice.Landing->X, 0.024, Advice.Landing->Y)));
	}

	FVector2D Size(16., 9.);
	if (const UGameViewportClient* Viewport = GetWorld()->GetGameViewport())
	{
		Viewport->GetViewportSize(Size);
	}
	Follow.Update(State, Size.Y > 0. ? Size.X / Size.Y : 16. / 9.);
	Next.Lens = Follow.Location();
	Next.Pitch = Follow.Pitch();
	Next.FieldOfView = Follow.FieldOfView();
	Next.Width = Follow.Width();
	if (Next.Poses.IsValidIndex(Watched))
	{
		Next.Pitch = 12.;
		Next.FieldOfView = 30.;
		const FVector At = State.Players[Watched].Points[2] * FVector(1., 0., 1.) + FVector(0., 0.95, 0.);
		Next.Lens = At + FVector(0., FMath::Sin(FMath::DegreesToRadians(Next.Pitch)), FMath::Cos(FMath::DegreesToRadians(Next.Pitch))) * 7.;
	}
	if (bResting)
	{
		Next.Lens = FVector(0., 9., 46.);
		Next.Pitch = 7.;
		Next.FieldOfView = 62.;
		Follow.Reset();
	}
	// The same state again, as after a change of camera, replaces itself.
	if (Next.Tick != Newest.Tick)
	{
		Last = MoveTemp(Newest);
	}
	Newest = MoveTemp(Next);
	if (!bSmooth)
	{
		Draw(Newest);
	}
}

void AMatchView::Rest()
{
	FSimState State;
	State.TeamSize = 11;
	State.HalfWidth = 34.;
	State.HalfLength = 52.5;
	State.Players.SetNum(2 * State.TeamSize);
	for (FSimPlayer& Player : State.Players)
	{
		for (FVector& Point : Player.Points)
		{
			Point = FVector(1000., 0., 0.);
		}
	}
	State.Ball = FVector(0., 0.11, 0.);
	bResting = true;
	Show(State);
	bResting = false;
	Glide(1.);
}

void AMatchView::Glide(double Alpha)
{
	if (bSmooth && Newest.Tick != INDEX_NONE)
	{
		Draw(FMatchPicture::Between(Last, Newest, FMath::Clamp(Alpha, 0., 1.)));
	}
}

void AMatchView::Draw(const FMatchPicture& Picture)
{
	using namespace FootBallCoords;
	for (int32 I = 0; I < Picture.Poses.Num(); ++I)
	{
		AActor* Shown = Skins.IsEmpty() ? static_cast<AActor*>(Figures[I]) : Skins[I];
		Shown->SetActorHiddenInGame(!Picture.OnPitch[I]);
		if (!Picture.OnPitch[I])
		{
			continue;
		}
		if (Skins.IsEmpty())
		{
			Figures[I]->Show(Picture.Poses[I]);
		}
		else
		{
			Skins[I]->Show(Picture.Poses[I]);
		}
	}
	const FQuat Turn = Rotation(Picture.BallTurn);
	const FVector Centre = Position(Picture.Ball);
	Ball[0]->SetWorldTransform(FTransform(Turn, Centre, FVector(0.22)));
	for (int32 I = 0; I < Spots.Num(); ++I)
	{
		const FVector Out = Turn.RotateVector(Direction(Spots[I]));
		Ball[I + 1]->SetWorldTransform(FTransform(FRotationMatrix::MakeFromZ(Out).ToQuat(),
			Centre + Out * 10.2, FVector(0.075, 0.075, 0.022)));
	}
	// Under a high ball the spot shows where it is over the grass.
	Landing->SetVisibility(Picture.Ball.Y > 0.55);
	Landing->SetWorldTransform(FTransform(FQuat::Identity,
		Position(FVector(Picture.Ball.X, 0.012, Picture.Ball.Z)), FVector(0.34, 0.34, 0.005)));
	if (Selected != INDEX_NONE)
	{
		const FVector& At = Picture.Poses[Selected].At[0];
		Marker->SetWorldLocation(Position(FVector(At.X, 0.02, At.Z)));
	}
	if (Directed != INDEX_NONE)
	{
		const FVector& At = Picture.Poses[Directed].At[0];
		Runner->SetWorldLocation(Position(FVector(At.X, 0.022, At.Z)));
	}
	const bool bFlat = Follow.View() == FLiveCamera::EView::Overhead;
	Camera->SetProjectionMode(bFlat ? ECameraProjectionMode::Orthographic : ECameraProjectionMode::Perspective);
	Camera->SetFieldOfView(Picture.FieldOfView);
	Camera->SetOrthoWidth(Picture.Width * 100.);
	Camera->SetWorldLocationAndRotation(Position(Picture.Lens), FRotator(-Picture.Pitch, 0., 0.));
}
