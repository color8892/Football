#include "Body/LiveBody.h"

#include "Sim/SimState.h"

namespace
{
	const FVector Up(0., 1., 0.);
	constexpr double Limb = 0.452;
	/** Longest hip to ankle that still bends the knee. */
	constexpr double Reach = 0.898;

	double Dot(const FVector& A, const FVector& B) { return FVector::DotProduct(A, B); }
	FVector Cross(const FVector& A, const FVector& B) { return FVector::CrossProduct(A, B); }
	FVector Slide(const FVector& V, const FVector& Normal) { return V - Normal * Dot(V, Normal); }

	/** A falling player may be nearly parallel to where they faced. */
	FAxes Along(const FVector& Direction, const FVector& Forward)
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
	FVector Joint(const FVector& Start, const FVector& End, const FVector& Pole, double Length)
	{
		const FVector Axis = (End - Start).GetSafeNormal();
		const FVector Bend = Slide(Pole, Axis).GetSafeNormal();
		return (Start + End) * 0.5
			+ Bend * FMath::Sqrt(FMath::Max(0.0001, Length * Length - FVector::DistSquared(Start, End) * 0.25));
	}

	/** Lowest point of the two ellipsoids that stand for the boot and its sole, from the ankle. */
	double Bottom(const FAxes& Boot)
	{
		const FVector Rise(Boot.X.Y, Boot.Y.Y, Boot.Z.Y);
		const double Shell = -0.015 * Rise.Y - (Rise * FVector(0.0595, 0.055, 0.1355)).Size();
		const double Sole = -0.048 * Rise.Y - (Rise * FVector(0.061, 0.022, 0.1365)).Size();
		return 0.049 * Rise.Z + FMath::Min(Shell, Sole);
	}

	/** Lifts the heel of a foot that the leg cannot reach flat. */
	FAxes Roll(const FVector& Hip, const FVector& Ankle, const FAxes& Boot)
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
	FVector AbovePitch(const FVector& Point, const FVector& A, const FVector& B, double Limit)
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

double FLivePose::Sole(int32 Side) const
{
	return At[12 + 3 * Side].Y + Bottom(Axes[12 + 3 * Side]);
}

bool FLivePose::IsValid() const
{
	for (int32 I = 0; I < Count; ++I)
	{
		if (At[I].ContainsNaN() || Axes[I].X.ContainsNaN() || Axes[I].Y.ContainsNaN() || Axes[I].Z.ContainsNaN()
			|| FMath::Abs(Axes[I].Determinant() - 1.) > 0.002)
		{
			return false;
		}
	}
	return true;
}

FLiveBody::FLiveBody(const FMotionBank* Bank)
{
	if (Bank)
	{
		Motion.Emplace(*Bank);
	}
}

const FLivePose& FLiveBody::Stream(const FSimPlayer& Player, int32 Tick)
{
	FVector Face = FVector(Player.Face.X, 0., Player.Face.Z).GetSafeNormal();
	if (Face.IsZero())
	{
		Face = FVector(0., 0., -1.);
	}
	const FVector Across = Cross(Up, Face);
	const FAxes Flat = {Across, Up, Face};
	const TArray<FVector>& Solved = Player.Joints;
	const bool bSolved = Solved.Num() == FLivePose::Count;
	const FVector Head = Player.Points[0];
	const FVector Chest = Player.Points[1];
	const FVector Pelvis = Player.Points[2];
	double Gait = 0.;
	if (Motion)
	{
		Motion->Update(Player, Pelvis, Face, Tick);
		Gait = Motion->Weight;
	}
	FAxes Trunk = Along(Chest - Pelvis, Face);
	FVector Neck = Head - (Head - Chest).GetSafeNormal() * 0.18;
	if (bSolved)
	{
		Neck = Head + Solved[2] - Solved[3];
		Trunk = Along(Chest - Pelvis, Cross(Solved[4] - Solved[7], Trunk.Y));
	}
	const auto Place = [this](int32 Part, const FVector& At, const FAxes& Axes)
	{
		Body.At[Part] = At;
		Body.Axes[Part] = Axes;
	};
	Body.Face = Face;
	Place(0, Pelvis, Along(Chest - Pelvis, Face));
	Place(1, Chest, Along(Neck - Chest, Trunk.Z));
	Place(2, Neck, Along(Head - Neck, Trunk.Z));
	Place(3, Head, Along(Head - Neck, Trunk.Z));
	Body.ToeHeight = Player.Boot > 0.05 ? 0.015 : -0.025;
	for (int32 J = 0; J < 2; ++J)
	{
		const double Side = 1. - 2. * J;
		const int32 Arm = 4 + 3 * J;
		const FVector Shoulder = bSolved ? Solved[Arm] : Chest + Trunk.X * Side * 0.19;
		FVector Wrist = bSolved ? Solved[Arm + 2] : Player.Points[5 + J];
		FVector Elbow = bSolved ? Solved[Arm + 1] : Joint(Shoulder, Wrist, Trunk.X * Side * 0.5 - Face, 0.30);
		if (Gait > 0.)
		{
			// Blend from the shoulder, then close the elbow again on equal links.
			const TArray<FVector3f>& Pose = Motion->Pose;
			const int32 K = 5 + 3 * J;
			const FVector Span = Trunk.Turn(FVector(Pose[K + 2] - Pose[K]));
			const FVector Guide = Trunk.Turn(FVector(Pose[K + 1] - Pose[K])) - Span * 0.5;
			Wrist = FMath::Lerp(Wrist, Shoulder + Span.GetClampedToMaxSize(0.574), Gait);
			const FVector Bend = Elbow - (Shoulder + Wrist) * 0.5;
			Elbow = Joint(Shoulder, Wrist, FMath::Lerp(Bend, Guide, Gait), 0.29);
		}
		Elbow.Y = FMath::Max(Elbow.Y, 0.045);
		Body.Palms[J] = (1. - FMath::SmoothStep(0.05, 0.11, Wrist.Y)) * (1. - FMath::SmoothStep(0.3, 0.6, Pelvis.Y));
		Place(Arm, Shoulder, Along(Elbow - Shoulder, Face));
		Place(Arm + 1, Elbow, Along(Wrist - Elbow, Face));
		Place(Arm + 2, Wrist, Along(Wrist - Elbow, Face));

		const int32 Leg = 10 + 3 * J;
		const FVector Hip = bSolved ? Solved[Leg] : Pelvis + Across * Side * 0.095;
		const FVector Toe = Player.Points[3 + J];
		const FVector Anchor(0., Body.ToeHeight, 0.11);
		// A foot left behind stands on its toes.
		const double Heel = FMath::SmoothStep(0.03, 0.36, Dot(Hip - Toe, Face)) * 0.75;
		FAxes Boot = FAxes::Around(Across, Heel) * Flat;
		Boot = Roll(Hip, Toe - Boot.Turn(Anchor), Boot);
		FVector Ankle = Toe - Boot.Turn(Anchor);
		if (Ankle.Y + Bottom(Boot) < -0.00001)
		{
			// That would push the sole into the grass. Turn back around the toe, which must not move.
			double Low = 0.;
			double High = FMath::Asin(FMath::Clamp(-Boot.Z.Y, 0., 1.));
			for (int32 Step = 0; Step < 7; ++Step)
			{
				const double Angle = (Low + High) * 0.5;
				const FAxes Test = FAxes::Around(Across, Angle) * Flat;
				(Toe.Y - Test.Turn(Anchor).Y + Bottom(Test) >= 0. ? Low : High) = Angle;
			}
			Boot = FAxes::Around(Across, Low) * Flat;
			Ankle = Toe - Boot.Turn(Anchor);
		}
		FVector Pole = Face + Across * Side * 0.16;
		if (bSolved)
		{
			const FVector Bent = Solved[Leg + 1] - (Hip + Solved[Leg + 2]) * 0.5;
			Pole = FMath::Lerp(Pole, Bent.GetSafeNormal(), FMath::SmoothStep(0.02, 0.10, Bent.Size()));
		}
		if (Gait > 0.)
		{
			// The recording only says where the knee points.
			const TArray<FVector3f>& Pose = Motion->Pose;
			const int32 K = 11 + 4 * J;
			const FVector Bend(Pose[K + 1] - (Pose[K] + Pose[K + 2]) * 0.5f);
			Pole = FMath::Lerp(Pole, Flat.Turn(Bend.GetSafeNormal()), Gait * 0.34);
		}
		const FVector Knee = AbovePitch(Joint(Hip, Ankle, Pole, Limb), Hip, Ankle, 0.045);
		Place(Leg, Hip, Along(Knee - Hip, Face));
		Place(Leg + 1, Knee, Along(Ankle - Knee, Face));
		Place(Leg + 2, Ankle, Boot);
	}
	return Body;
}
