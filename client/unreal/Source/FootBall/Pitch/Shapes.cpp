#include "Pitch/Shapes.h"

#include "Components/StaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "GameFramework/Actor.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "ProceduralMeshComponent.h"
#include "UObject/Package.h"

UStaticMesh* FootBallShapes::Sphere()
{
	return LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Sphere.Sphere"));
}

UStaticMesh* FootBallShapes::Cylinder()
{
	return LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cylinder.Cylinder"));
}

UStaticMesh* FootBallShapes::Plane()
{
	return LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Plane.Plane"));
}

UMaterialInterface* FootBallShapes::Paint(const FLinearColor& Color)
{
	static TMap<FString, TWeakObjectPtr<UMaterialInstanceDynamic>> Made;
	TWeakObjectPtr<UMaterialInstanceDynamic>& Paint = Made.FindOrAdd(Color.ToString());
	if (!Paint.IsValid())
	{
		UMaterialInterface* Base = LoadObject<UMaterialInterface>(nullptr,
			TEXT("/Engine/BasicShapes/BasicShapeMaterial.BasicShapeMaterial"));
		Paint = UMaterialInstanceDynamic::Create(Base, GetTransientPackage());
		Paint->SetVectorParameterValue(TEXT("Color"), Color);
	}
	return Paint.Get();
}

UStaticMeshComponent* FootBallShapes::Add(AActor& Owner, UStaticMesh* Mesh, const FLinearColor& Color, bool bShadow)
{
	UStaticMeshComponent* Part = NewObject<UStaticMeshComponent>(&Owner);
	Part->SetMobility(EComponentMobility::Movable);
	Part->SetStaticMesh(Mesh);
	Part->SetMaterial(0, Paint(Color));
	Part->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	Part->SetGenerateOverlapEvents(false);
	Part->SetCastShadow(bShadow);
	// Everything is placed in the world. Parents only keep the parts together.
	Part->SetUsingAbsoluteLocation(true);
	Part->SetUsingAbsoluteRotation(true);
	Part->SetUsingAbsoluteScale(true);
	Part->SetupAttachment(Owner.GetRootComponent());
	Part->RegisterComponent();
	Owner.AddInstanceComponent(Part);
	return Part;
}

UProceduralMeshComponent* FootBallShapes::Ring(AActor& Owner, double Inner, double Outer, const FLinearColor& Color)
{
	constexpr int32 Count = 48;
	TArray<FVector> Points, Normals;
	TArray<int32> Triangles;
	for (int32 I = 0; I < Count; ++I)
	{
		double Sin, Cos;
		FMath::SinCos(&Sin, &Cos, 2. * UE_DOUBLE_PI * I / Count);
		Points.Append({FVector(Cos, Sin, 0.) * Inner * 100., FVector(Cos, Sin, 0.) * Outer * 100.});
		Normals.Append({FVector::UpVector, FVector::UpVector});
		const int32 A = I * 2, B = (I + 1) % Count * 2;
		Triangles.Append({A, B, A + 1, A + 1, B, B + 1});
	}
	UProceduralMeshComponent* Part = NewObject<UProceduralMeshComponent>(&Owner);
	Part->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	Part->SetCastShadow(false);
	Part->SetupAttachment(Owner.GetRootComponent());
	Part->RegisterComponent();
	Owner.AddInstanceComponent(Part);
	Part->CreateMeshSection(0, Points, Triangles, Normals, {}, {}, {}, false);
	Part->SetMaterial(0, Paint(Color));
	return Part;
}

FLinearColor FootBallShapes::Hex(const TCHAR* Code)
{
	return FLinearColor(FColor::FromHex(Code));
}
