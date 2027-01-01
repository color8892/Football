#include "Pitch/PitchActor.h"

#include "Components/DirectionalLightComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/TextureCube.h"
#include "KismetProceduralMeshLibrary.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Pitch/Shapes.h"
#include "ProceduralMeshComponent.h"
#include "Sim/Coords.h"

namespace
{
	/** Where the light comes from by day, and where the sun is in the picture of the sky, in degrees. */
	constexpr float SunYaw = 55.f;
	constexpr float PictureYaw = -52.9f;
	const TCHAR* const DaySky = TEXT("/Game/Look/DaySky.DaySky");

	/** Collects boxes in simulator axes into one mesh. */
	struct FBoxes
	{
		TArray<FVector> Points, Normals;
		TArray<int32> Triangles;
		TArray<FVector2D> UVs;
		TArray<FProcMeshTangent> Tangents;

		/** Angle turns around the upward axis, as seen in the simulator. */
		void Add(const FVector& Center, const FVector& Size, double Angle = 0.)
		{
			TArray<FVector> P, N;
			TArray<int32> T;
			TArray<FVector2D> U;
			TArray<FProcMeshTangent> G;
			UKismetProceduralMeshLibrary::GenerateBoxMesh(FVector(Size.Z, Size.X, Size.Y) * 50., P, T, N, U, G);
			const FQuat Turn = FootBallCoords::Rotation(FQuat(FVector(0., 1., 0.), Angle));
			const FVector At = FootBallCoords::Position(Center);
			for (const int32 I : T)
			{
				Triangles.Add(I + Points.Num());
			}
			for (int32 I = 0; I < P.Num(); ++I)
			{
				Points.Add(At + Turn.RotateVector(P[I]));
				Normals.Add(Turn.RotateVector(N[I]));
			}
			UVs.Append(U);
			Tangents.Append(G);
		}

		void Arc(const FVector& Center, double Radius, double Middle, double Half)
		{
			const int32 Count = FMath::Max(7, FMath::CeilToInt32(2. * Half * Radius / 0.3));
			for (int32 I = 0; I < Count; ++I)
			{
				const double A = Middle - Half + 2. * Half * (I + 0.5) / Count;
				Add(Center + FVector(FMath::Cos(A), 0., FMath::Sin(A)) * Radius,
					FVector(0.10, 0.02, 2. * Radius * FMath::Tan(Half / Count) + 0.015), -A);
			}
		}
	};
}

APitchActor::APitchActor()
{
	PrimaryActorTick.bCanEverTick = false;
	RootComponent = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	Lines = CreateDefaultSubobject<UProceduralMeshComponent>(TEXT("Lines"));
	Lines->SetupAttachment(RootComponent);
	Lines->SetCollisionEnabled(ECollisionEnabled::NoCollision);

	Sun = CreateDefaultSubobject<UDirectionalLightComponent>(TEXT("Sun"));
	Sun->SetupAttachment(RootComponent);
	Sun->SetMobility(EComponentMobility::Movable);
	Sun->SetRelativeRotation(FRotator(-56., SunYaw, 0.));
	Sun->SetIntensity(8.f);
	Sun->SetAtmosphereSunLight(true);
	Sun->DynamicShadowDistanceMovableLight = 12000.f;
	CreateDefaultSubobject<USkyAtmosphereComponent>(TEXT("Air"))->SetupAttachment(RootComponent);
	Sky = CreateDefaultSubobject<USkyLightComponent>(TEXT("Sky"));
	Sky->SetupAttachment(RootComponent);
	Sky->SetMobility(EComponentMobility::Movable);
	for (int32 I = 0; I < 4; ++I)
	{
		UDirectionalLightComponent* Flood = CreateDefaultSubobject<UDirectionalLightComponent>(*FString::Printf(TEXT("Flood%d"), I));
		Flood->SetupAttachment(RootComponent);
		Flood->SetMobility(EComponentMobility::Movable);
		Flood->SetRelativeRotation(FRotator(-42., 35. + 90. * I + (I % 2 ? 20. : 0.), 0.));
		Flood->SetIntensity(I < 2 ? 3.6f : 1.5f);
		Flood->SetForwardShadingPriority(4 - I);
		Flood->SetLightColor(FLinearColor(0.93f, 0.97f, 1.f));
		// Two of the four shadows are enough to show that there are several masts.
		Flood->SetCastShadows(I < 2);
		Flood->DynamicShadowDistanceMovableLight = 12000.f;
		Flood->SetAtmosphereSunLight(false);
		Flood->SetVisibility(false);
		Floods.Add(Flood);
	}
}

void APitchActor::Build(double Wide, double Deep)
{
	using FootBallShapes::Hex;
	const FLinearColor Chalk = Hex(TEXT("edf5e7"));
	UMaterialInterface* Turf = FootBallShapes::Look(TEXT("Grass"));
	UStaticMeshComponent* Ground = FootBallShapes::Add(*this, FootBallShapes::Plane(), Hex(TEXT("41761b")), false);
	Ground->SetWorldTransform(FTransform(FQuat::Identity, FVector::ZeroVector, FVector(600., 600., 1.)));
	if (Turf)
	{
		UMaterialInstanceDynamic* Mown = UMaterialInstanceDynamic::Create(Turf, this);
		Mown->SetVectorParameterValue(TEXT("Half"), FLinearColor(Deep, Wide, 0.f));
		Ground->SetMaterial(0, Mown);
	}

	if (UMaterialInterface* Clouds = FootBallShapes::Look(TEXT("Sky")))
	{
		Dome = FootBallShapes::Add(*this, FootBallShapes::Sphere(), FLinearColor::White, false);
		Dome->SetWorldScale3D(FVector(4000.));
		UMaterialInstanceDynamic* Shown = UMaterialInstanceDynamic::Create(Clouds, this);
		double Sin, Cos;
		FMath::SinCos(&Sin, &Cos, FMath::DegreesToRadians(PictureYaw - (SunYaw + 180.f)));
		Shown->SetVectorParameterValue(TEXT("Turn"), FLinearColor(Cos, Sin, 0.f));
		Shown->SetScalarParameterValue(TEXT("Glow"), 0.75f);
		Dome->SetMaterial(0, Shown);
	}

	FBoxes Box, Frame;
	// Lines lie just above the grass and have no height to trip over.
	Box.Add(FVector::ZeroVector, FVector(2. * Wide, 0.02, 0.10));
	Box.Arc(FVector::ZeroVector, 0.12, 0., PI);
	Box.Arc(FVector::ZeroVector, 9.15, 0., PI);
	const FVector2D Area = Wide < 30. ? FVector2D(13., 12.) : FVector2D(20.16, 16.5);
	for (const double D : {-1., 1.})
	{
		const double Z = D * Deep;
		Box.Add(FVector(0., 0., Z), FVector(2. * Wide + 0.1, 0.02, 0.10));
		Box.Add(FVector(Wide * D, 0., 0.), FVector(0.10, 0.02, 2. * Deep));
		const FVector Spot(0., 0., Z - D * 11.);
		Box.Arc(Spot, 0.08, 0., PI);
		Box.Arc(Spot, 9.15, -D * HALF_PI, FMath::Acos((Area.Y - 11.) / 9.15));
		for (const FVector2D& Rect : {Area, FVector2D(9.16, 5.5)})
		{
			Box.Add(FVector(0., 0., Z - D * Rect.Y), FVector(2. * Rect.X + 0.1, 0.02, 0.10));
			for (const double S : {-1., 1.})
			{
				Box.Add(FVector(Rect.X * S, 0., Z - D * Rect.Y * 0.5), FVector(0.10, 0.02, Rect.Y));
			}
		}
		// Posts, bar and net. The opening is 7.32 m by 2.44 m.
		for (const double S : {-1., 1.})
		{
			Box.Arc(FVector(Wide * S, 0., Z), 1., FMath::Atan2(-D, -S), UE_DOUBLE_PI / 4.);
			Frame.Add(FVector(S * 3.71, 1.22, Z), FVector(0.10, 2.44, 0.10));
			for (int32 J = 0; J < 6; ++J)
			{
				Frame.Add(FVector(S * 3.71, 1.22, Z + D * (J + 1) * 0.25), FVector(0.015, 2.44, 0.015));
			}
			for (int32 J = 0; J < 9; ++J)
			{
				Frame.Add(FVector(S * 3.71, J * 0.305, Z + D * 0.75), FVector(0.015, 0.015, 1.5));
			}
		}
		Frame.Add(FVector(0., 2.49, Z), FVector(7.52, 0.10, 0.10));
		for (int32 J = 0; J < 23; ++J)
		{
			Frame.Add(FVector((J - 11) * 0.335, 1.22, Z + D * 1.5), FVector(0.015, 2.44, 0.015));
			Frame.Add(FVector((J - 11) * 0.335, 2.44, Z + D * 0.75), FVector(0.015, 0.015, 1.5));
		}
		for (int32 J = 0; J < 9; ++J)
		{
			Frame.Add(FVector(0., J * 0.305, Z + D * 1.5), FVector(7.42, 0.015, 0.015));
		}
	}
	const auto Section = [this](int32 Index, const FBoxes& Of, UMaterialInterface* Material)
	{
		Lines->CreateMeshSection(Index, Of.Points, Of.Triangles, Of.Normals, Of.UVs, {}, Of.Tangents, false);
		Lines->SetMaterial(Index, Material);
	};
	UMaterialInterface* Paint = FootBallShapes::Look(TEXT("Paint"));
	Section(0, Box, Paint ? Paint : FootBallShapes::Paint(Chalk));
	Section(1, Frame, FootBallShapes::Paint(Chalk));
}

void APitchActor::Light(bool bNight)
{
	Sun->SetVisibility(!bNight);
	for (UDirectionalLightComponent* Flood : Floods)
	{
		Flood->SetVisibility(bNight);
	}
	if (Dome)
	{
		Dome->SetVisibility(!bNight);
	}
	// By day the clouds light the shadows. Without their picture the clear air does.
	// At night there is no sky, only what the stands and the haze send back.
	UTextureCube* Around = LoadObject<UTextureCube>(nullptr, bNight ? TEXT("/Engine/EngineResources/GrayTextureCube.GrayTextureCube") : DaySky);
	Sky->SetRealTimeCaptureEnabled(!Around);
	Sky->SourceType = Around ? SLS_SpecifiedCubemap : SLS_CapturedScene;
	Sky->SourceCubemapAngle = PictureYaw - (SunYaw + 180.f);
	Sky->SetCubemap(Around);
	// Sunlit grass lights the roof from below.
	Sky->SetLowerHemisphereColor(bNight ? FLinearColor::Black : FLinearColor(0.36f, 0.42f, 0.28f));
	Sky->SetLightColor(bNight ? FLinearColor(0.55f, 0.68f, 1.f) : FLinearColor::White);
	Sky->SetIntensity(bNight ? 0.35f : Around ? 0.55f : 2.6f);
}
