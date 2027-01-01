#pragma once

#include "CoreMinimal.h"

class UMaterialInterface;
class UStaticMesh;
class UStaticMeshComponent;
class UProceduralMeshComponent;

/** The plain shapes of the engine, 1 m across, in flat colours. */
namespace FootBallShapes
{
	UStaticMesh* Sphere();
	UStaticMesh* Cylinder();
	UStaticMesh* Plane();
	/** One material for each colour, shared by everything that wears it. */
	UMaterialInterface* Paint(const FLinearColor& Color);
	UStaticMeshComponent* Add(AActor& Owner, UStaticMesh* Mesh, const FLinearColor& Color, bool bShadow = true);
	/** A flat ring around the origin, facing up. Radii in metres. */
	UProceduralMeshComponent* Ring(AActor& Owner, double Inner, double Outer, const FLinearColor& Color);
	FLinearColor Hex(const TCHAR* Code);
}
