#include "Body/LiveBody.h"

#include "Body/Limbs.h"
#include "Sim/SimState.h"

using namespace FootBallLimbs;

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
	// A head nearer than the neck is long puts the neck behind the chest. The chest must not turn
	// over with it, as it does in Godot.
	Place(1, Chest, Along(bSolved ? Neck - Chest : Head - Chest, Trunk.Z));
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
