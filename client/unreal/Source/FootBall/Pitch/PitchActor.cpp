#include "Pitch/PitchActor.h"

#include "Components/DirectionalLightComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "KismetProceduralMeshLibrary.h"
#include "Pitch/Shapes.h"
#include "ProceduralMeshComponent.h"
#include "Sim/Coords.h"

namespace
{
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

	UDirectionalLightComponent* Sun = CreateDefaultSubobject<UDirectionalLightComponent>(TEXT("Sun"));
	Sun->SetupAttachment(RootComponent);
	Sun->SetMobility(EComponentMobility::Movable);
	Sun->SetRelativeRotation(FRotator(-47., 55., 0.));
	Sun->SetIntensity(8.f);
	Sun->SetAtmosphereSunLight(true);
	Sun->DynamicShadowDistanceMovableLight = 12000.f;
	CreateDefaultSubobject<USkyAtmosphereComponent>(TEXT("Air"))->SetupAttachment(RootComponent);
	USkyLightComponent* Sky = CreateDefaultSubobject<USkyLightComponent>(TEXT("Sky"));
	Sky->SetupAttachment(RootComponent);
	Sky->SetMobility(EComponentMobility::Movable);
	Sky->bRealTimeCapture = true;
}

void APitchActor::Build(double Wide, double Deep)
{
	using FootBallShapes::Hex;
	const FLinearColor Chalk = Hex(TEXT("edf5e7"));
	const auto Ground = [this](double X, double Z, double SizeX, double SizeZ, double Height, const FLinearColor& Color)
	{
		UStaticMeshComponent* Part = FootBallShapes::Add(*this, FootBallShapes::Plane(), Color, false);
		Part->SetWorldTransform(FTransform(FQuat::Identity, FootBallCoords::Position(FVector(X, Height, Z)),
			FVector(SizeZ, SizeX, 1.)));
	};
	Ground(0., 0., 600., 600., -0.03, Hex(TEXT("2c5a1c")));
	constexpr int32 Stripes = 20;
	const double Stripe = 2. * (Deep + 3.) / Stripes;
	for (int32 I = 0; I < Stripes; ++I)
	{
		Ground(0., -Deep - 3. + (I + 0.5) * Stripe, 2. * Wide + 6., Stripe, 0.,
			Hex(I % 2 ? TEXT("4f8a22") : TEXT("41761b")));
	}

	FBoxes Box;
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
			Box.Add(FVector(S * 3.71, 1.22, Z), FVector(0.10, 2.44, 0.10));
			for (int32 J = 0; J < 6; ++J)
			{
				Box.Add(FVector(S * 3.71, 1.22, Z + D * (J + 1) * 0.25), FVector(0.015, 2.44, 0.015));
			}
			for (int32 J = 0; J < 9; ++J)
			{
				Box.Add(FVector(S * 3.71, J * 0.305, Z + D * 0.75), FVector(0.015, 0.015, 1.5));
			}
		}
		Box.Add(FVector(0., 2.49, Z), FVector(7.52, 0.10, 0.10));
		for (int32 J = 0; J < 23; ++J)
		{
			Box.Add(FVector((J - 11) * 0.335, 1.22, Z + D * 1.5), FVector(0.015, 2.44, 0.015));
			Box.Add(FVector((J - 11) * 0.335, 2.44, Z + D * 0.75), FVector(0.015, 0.015, 1.5));
		}
		for (int32 J = 0; J < 9; ++J)
		{
			Box.Add(FVector(0., J * 0.305, Z + D * 1.5), FVector(7.42, 0.015, 0.015));
		}
	}
	Lines->CreateMeshSection(0, Box.Points, Box.Triangles, Box.Normals, Box.UVs, {}, Box.Tangents, false);
	Lines->SetMaterial(0, FootBallShapes::Paint(Chalk));
}
