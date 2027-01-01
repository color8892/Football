#pragma once

#include "Body/Axes.h"

/** What keeps limbs whole: two-link joints, boots on the grass. Simulator axes, metres. */
namespace FootBallLimbs
{
	inline const FVector Up(0., 1., 0.);
	constexpr double Limb = 0.452;
	/** Longest hip to ankle that still bends the knee. */
	constexpr double Reach = 0.898;

	inline double Dot(const FVector& A, const FVector& B) { return FVector::DotProduct(A, B); }
	inline FVector Cross(const FVector& A, const FVector& B) { return FVector::CrossProduct(A, B); }
	inline FVector Slide(const FVector& V, const FVector& Normal) { return V - Normal * Dot(V, Normal); }

	/** A falling player may be nearly parallel to where they faced. */
	inline FAxes Along(const FVector& Direction, const FVector& Forward)
	{
		FVector Y = Direction.GetSafeNormal();
		if (Y.IsNearlyZero(1e-5))
		{
			Y = Up;
		}
		FVector X = Cross(Y, Forward);
		if (X.SizeSquared() < 0.0001)
		{
			X = Cross(Y, FMath::Abs(Y.Y) < 0.9 ? Up : FVector(0., 0., 1.));
		}
		X.Normalize();
		return {X, Y, Cross(X, Y)};
	}

	/** Two equal links from Start to End, bent towards Pole. */
	inline FVector Joint(const FVector& Start, const FVector& End, const FVector& Pole, double Length)
	{
		const FVector Axis = (End - Start).GetSafeNormal();
		const FVector Bend = Slide(Pole, Axis).GetSafeNormal();
		return (Start + End) * 0.5
			+ Bend * FMath::Sqrt(FMath::Max(0.0001, Length * Length - FVector::DistSquared(Start, End) * 0.25));
	}

	/** Lowest point of the two ellipsoids that stand for the boot and its sole, from the ankle. */
	inline double Bottom(const FAxes& Boot)
	{
		const FVector Rise(Boot.X.Y, Boot.Y.Y, Boot.Z.Y);
		const double Shell = -0.015 * Rise.Y - (Rise * FVector(0.0595, 0.055, 0.1355)).Size();
		const double Sole = -0.048 * Rise.Y - (Rise * FVector(0.061, 0.022, 0.1365)).Size();
		return 0.049 * Rise.Z + FMath::Min(Shell, Sole);
	}

	/** Lifts the heel of a foot that the leg cannot reach flat. */
	inline FAxes Roll(const FVector& Hip, const FVector& Ankle, const FAxes& Boot)
	{
		if (FVector::DistSquared(Hip, Ankle) <= Reach * Reach)
		{
			return Boot;
		}
		const FVector Foot(0., 0.015, 0.11);
		const FVector V = Boot.Inverse().Turn(Hip - Ankle) - Foot;
		const double A = V.Y * Foot.Y + V.Z * Foot.Z;
		const double B = V.Z * Foot.Y - V.Y * Foot.Z;
		const double Length = FMath::Sqrt(A * A + B * B);
		if (B >= 0. || Length < 0.00001)
		{
			return Boot;
		}
		const double Cos = (Reach * Reach - V.SizeSquared() - Foot.SizeSquared()) / (2. * Length);
		const double Angle = FMath::Atan2(B, A) + FMath::Acos(FMath::Clamp(Cos, -1., 1.));
		// Toes that point down already do not turn further.
		const double Limit = FMath::Clamp(1.10 - FMath::Asin(FMath::Clamp(-Boot.Z.Y, -1., 1.)), 0., 0.52);
		return Boot * FAxes::Around(FVector(1., 0., 0.), FMath::Clamp(Angle, 0., Limit));
	}

	/** Turns a knee around the line from A to B until it is over the grass. */
	inline FVector AbovePitch(const FVector& Point, const FVector& A, const FVector& B, double Limit)
	{
		if (Point.Y >= Limit)
		{
			return Point;
		}
		const FVector Axis = (B - A).GetSafeNormal();
		const FVector Mid = (A + B) * 0.5;
		const FVector Rise = Slide(Up, Axis);
		if (Rise.SizeSquared() < 0.000001)
		{
			return Point;
		}
		const double Radius = FVector::Dist(Point, Mid);
		const double Height = FMath::Clamp((Limit - Mid.Y) / Rise.Size(), -Radius, Radius);
		FVector Side = Cross(Axis, Rise).GetSafeNormal();
		if (Dot(Side, Point - Mid) < 0.)
		{
			Side = -Side;
		}
		return Mid + Rise.GetSafeNormal() * Height + Side * FMath::Sqrt(FMath::Max(0., Radius * Radius - Height * Height));
	}
}
