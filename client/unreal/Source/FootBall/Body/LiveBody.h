#pragma once

#include "Body/Axes.h"
#include "Body/LiveMotion.h"

/** The 16 parts of a player, in the order of the simulator's solved joints. */
enum class EBodyPart : uint8
{
	Hips, Chest, Neck, Head,
	LeftArm, LeftForeArm, LeftHand, RightArm, RightForeArm, RightHand,
	LeftThigh, LeftShin, LeftBoot, RightThigh, RightShin, RightBoot,
	Count
};

/** Where each part starts and how it is turned, in simulator axes and metres. */
struct FLivePose
{
	static constexpr int32 Count = int32(EBodyPart::Count);
	FVector At[Count];
	/** Y points along the part, except for boots: there Z points to the toe. */
	FAxes Axes[Count];
	FVector Face = FVector(0, 0, -1);
	/** Where the simulator's toe mark sits above the sole of the boot. */
	double ToeHeight = 0.015;
	/** How far each hand lies flat on the ground, 0 to 1. */
	double Palms[2] = {0, 0};

	/** Index 0 is the left side, 1 the right. */
	FVector Toe(int32 Side) const { return At[12 + 3 * Side] + Axes[12 + 3 * Side].Turn(FVector(0., ToeHeight, 0.11)); }
	/** The lowest point of the boot over the grass. */
	double Sole(int32 Side) const;
	bool IsValid() const;
};

/** Builds the pose of one player from each state. Remembers only the stride. */
class FLiveBody
{
public:
	/** Keepers and matches without recorded strides pass no bank. */
	explicit FLiveBody(const FMotionBank* Bank = nullptr);
	const FLivePose& Stream(const FSimPlayer& Player, int32 Tick);
	const FLivePose& Pose() const { return Body; }
	const FLiveMotion* Stride() const { return Motion.GetPtrOrNull(); }

private:
	FLivePose Body;
	TOptional<FLiveMotion> Motion;
};
