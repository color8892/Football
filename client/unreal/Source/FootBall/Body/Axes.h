#pragma once

#include "CoreMinimal.h"

/** Where the axes of a body part point, in simulator axes: X left, Y along or up, Z ahead. */
struct FAxes
{
	FVector X = FVector(1, 0, 0);
	FVector Y = FVector(0, 1, 0);
	FVector Z = FVector(0, 0, 1);

	FVector Turn(const FVector& V) const { return X * V.X + Y * V.Y + Z * V.Z; }
	FAxes operator*(const FAxes& B) const { return {Turn(B.X), Turn(B.Y), Turn(B.Z)}; }
	FAxes Inverse() const { return {FVector(X.X, Y.X, Z.X), FVector(X.Y, Y.Y, Z.Y), FVector(X.Z, Y.Z, Z.Z)}; }
	double Determinant() const { return FVector::DotProduct(FVector::CrossProduct(X, Y), Z); }
	FQuat ToQuat() const { return FMatrix(X, Y, Z, FVector::ZeroVector).ToQuat().GetNormalized(); }
	static FAxes From(const FQuat& Q)
	{
		return {Q.RotateVector(FVector(1, 0, 0)), Q.RotateVector(FVector(0, 1, 0)), Q.RotateVector(FVector(0, 0, 1))};
	}
	static FAxes Around(const FVector& Axis, double Angle) { return From(FQuat(Axis, Angle)); }
};
