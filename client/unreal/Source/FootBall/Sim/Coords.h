#pragma once

#include "CoreMinimal.h"

/**
 * The only place where simulator axes meet Unreal axes.
 * Simulator: metres, right-handed, +X right, +Y up, -Z up the screen.
 * Unreal: centimetres, left-handed, +X forward, +Y right, +Z up.
 */
namespace FootBallCoords
{
	inline FVector Direction(const FVector& V) { return FVector(-V.Z, V.X, V.Y); }
	inline FVector Position(const FVector& V) { return Direction(V) * 100.; }
	inline FVector ToSim(const FVector& V) { return FVector(V.Y, V.Z, -V.X) / 100.; }
	/** The map mirrors space, so the axis of a rotation changes sign as well. */
	inline FQuat Rotation(const FQuat& Q) { return FQuat(Q.Z, -Q.X, -Q.Y, Q.W); }
}
