#include "Play/LiveCamera.h"

#include "Sim/SimState.h"

double FLiveCamera::Pitch() const
{
	return Mode == EView::Broadcast ? 27. : 40.2;
}

double FLiveCamera::FieldOfView() const
{
	return 42.;
}

double FLiveCamera::TanX() const
{
	return FMath::Tan(FMath::DegreesToRadians(FieldOfView() * 0.5));
}

double FLiveCamera::Width() const
{
	return 2. * Distance * TanX();
}

void FLiveCamera::Use(EView InView)
{
	Mode = InView;
	Reset();
}

FVector FLiveCamera::Location() const
{
	double Sin, Cos;
	FMath::SinCos(&Sin, &Cos, FMath::DegreesToRadians(Pitch()));
	return Focus + FVector(0., Sin, Cos) * Distance;
}

double FLiveCamera::Depth(const FVector& Point) const
{
	if (Mode == EView::Overhead)
	{
		return Distance;
	}
	double Sin, Cos;
	FMath::SinCos(&Sin, &Cos, FMath::DegreesToRadians(Pitch()));
	return FMath::Max(1., Distance - FVector::DotProduct(Point - Focus, FVector(0., Sin, Cos)));
}

FVector2D FLiveCamera::Project(const FVector& Point) const
{
	double Sin, Cos;
	FMath::SinCos(&Sin, &Cos, FMath::DegreesToRadians(Pitch()));
	const FVector Away = Point - Focus;
	const double Far = Depth(Point);
	return FVector2D(Away.X / (Far * TanX()), (Away.Y * Cos - Away.Z * Sin) / (Far * TanY()));
}

/** Moves the focus over the grass until the point is inside the safe part. */
void FLiveCamera::Keep(const FVector& Point, double WideX, double WideY)
{
	const double Sin = FMath::Sin(FMath::DegreesToRadians(Pitch()));
	for (int32 I = 0; I < 12; ++I)
	{
		const FVector2D At = Project(Point);
		const FVector2D Over(At.X - FMath::Clamp(At.X, -WideX, WideX), At.Y - FMath::Clamp(At.Y, -WideY, WideY));
		if (Over.IsNearlyZero(1e-6))
		{
			return;
		}
		const double Far = Depth(Point);
		Focus.X += Over.X * Far * TanX();
		Focus.Z -= Over.Y * Far * TanY() / Sin;
	}
}

void FLiveCamera::Update(const FSimState& State, double InAspect)
{
	Aspect = FMath::Max(InAspect, 0.5);
	const FVector Spot(State.Ball.X, 0., State.Ball.Z);
	FVector Runner = Spot;
	if (State.Players.IsValidIndex(State.Selected))
	{
		Runner = State.Players[State.Selected].Points[2];
		Runner.Y = 0.;
	}
	const double Delta = (State.Tick - LastTick) / 120.;
	const FVector Moved = Spot - Previous;
	const bool bCut = LastTick == INDEX_NONE || Delta <= 0. || Delta > 0.3 || Moved.Size() > 7.;
	Lead = bCut ? FVector::ZeroVector
		: FMath::Lerp(Lead, (Moved * 0.25 / Delta).GetClampedToMaxSize(4.), 1. - FMath::Exp(-5. * Delta));

	const FVector Reach = (Runner - Spot).GetClampedToMaxSize(18.);
	FVector Aim = Spot + Reach * 0.4 + Lead;
	// Show more of the grass blue is heading for.
	Aim.Z += State.AttackZ * (Mode == EView::Broadcast ? 4. : 0.);
	Aim.X = FMath::Clamp(Aim.X, 7. - State.HalfWidth, State.HalfWidth - 7.);
	Aim.Z = FMath::Clamp(Aim.Z, 7. - State.HalfLength, State.HalfLength - 2.);
	Aim.Y = 0.9;
	const double Room = FMath::Min(54., 31. + Reach.Size() * 1.0 + State.Ball.Y * 1.2);
	// Where both fit, head for a picture of both. The ball wins otherwise.
	FLiveCamera Goal = *this;
	Goal.Focus = Aim;
	Goal.Distance = Room;
	Goal.Keep(Runner, 0.9, 0.78);
	Goal.Keep(State.Ball);
	const FVector2D Seen = Goal.Project(Runner);
	if (FMath::Abs(Seen.X) < 0.93 && FMath::Abs(Seen.Y) < 0.82)
	{
		Aim = Goal.Focus;
	}
	if (bCut)
	{
		Focus = Aim;
		Distance = Room;
	}
	else
	{
		// No faster than the eye can follow when the player changes far away.
		Focus += ((Aim - Focus) * (1. - FMath::Exp(-4.5 * Delta))).GetClampedToMaxSize(36. * Delta);
		// Open out quickly, come closer slowly.
		Distance += FMath::Min((Room - Distance) * (1. - FMath::Exp(-(Room > Distance ? 3.5 : 1.2) * Delta)), 24. * Delta);
	}
	// The ball always wins, even over the selected player.
	Keep(State.Ball);
	Previous = Spot;
	LastTick = State.Tick;
}
