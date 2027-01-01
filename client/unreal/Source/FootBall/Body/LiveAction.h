#pragma once

#include "Body/LiveBody.h"

struct FSimPlayer;
struct FSimState;

/** A recorded move, and the moment in it at which the ball is met. Seconds. */
struct FActionClip
{
	const TCHAR* Name;
	double First;
	double Key;
	double Last;
	/** The leg that meets the ball: 0 left, 1 right, or none. */
	int32 Leg;
};

/**
 * Shows recorded kicks, headers, tackles and saves over the live poses.
 *
 * The simulator decides who meets the ball, when and with what. A move starts from
 * what it has already decided or from where the ball is flying, never from later
 * states. Its key moment falls on the touch, and there the part that touches the
 * ball is exactly where the simulator has it.
 */
class FLiveActions
{
public:
	FLiveActions();
	explicit FLiveActions(const FMotionBank* InBank) : Bank(InBank) {}
	/** Once per state, before the poses of that state. */
	void Update(const FSimState& State);
	/** Once per state too: what the joints did last is remembered here. */
	FLivePose Apply(const FLivePose& Base, const FSimPlayer& Player, int32 Index);

	enum class EKind : uint8 { None, Kick, Header, Tackle, Dive, Save, Leap, Throw, Trap };
	/** What a clip moves. Each has its own weight, so that nothing jumps between two moves. */
	enum { Hips, Trunk, Arms, LeftLeg, RightLeg, Groups };
	static constexpr int32 Joints = 19;

	struct FMove
	{
		EKind Kind = EKind::None;
		const FActionClip* Action = nullptr;
		const FMotionClip* Clip = nullptr;
		bool bMirror = false;
		/** The striking leg as shown, after mirroring. */
		int32 Leg = INDEX_NONE;
		double Cursor = 0;
		/** When the ball is to be met, if known. */
		TOptional<int32> Due;
		/** The decision this belongs to. */
		int32 Since = INDEX_NONE;
		bool bMet = false;
		bool bLeaving = false;
		/** A tackler who goes to ground. */
		bool bSlide = false;
		double Weight[Groups] = {};
		/** How firmly each of the seven marks holds its part. */
		double Grip[7] = {};
		/** Where the striking foot of a dead ball has to go: the simulator sends no mark for it. */
		FVector Spot = FVector::ZeroVector;
		double SpotGrip = 0;
		/** How firmly both hands hold the ball for a throw-in, and where it is. */
		double Carry = 0;
		FVector Ball = FVector::ZeroVector;
		/** A pass: shorter after the ball than a shot. */
		bool bSoft = false;
		/** The clip as shown, mirrored, in metres around the player. */
		FVector3f Pose[Joints];
		/** What is left of the last break in the clip. */
		FVector3f Rest[Joints];
		/** Seconds since that break. */
		double Healing = 0;
		/** How far the reaching hands take the trunk along. */
		FVector Pull = FVector::ZeroVector;
		/** Where elbows and knees pointed last: two arms, two legs. Zero before the first time. */
		FVector Poles[4] = {FVector::ZeroVector, FVector::ZeroVector, FVector::ZeroVector, FVector::ZeroVector};
		/** From the axes of the simulator to those of the clip: hips, chest, neck, head and both boots. */
		FQuat Turns[6] = {FQuat::Identity, FQuat::Identity, FQuat::Identity, FQuat::Identity, FQuat::Identity, FQuat::Identity};
		bool IsShown() const;
		/** Going to ground for the ball, or getting up from there. */
		bool IsSlide() const;
	};
	const FMove& Move(int32 Index) const { return Moves[Index]; }
	int32 Num() const { return Moves.Num(); }
	static TConstArrayView<FActionClip> Clips();

private:
	void Start(FMove& Move, EKind Kind, const TCHAR* Name, bool bMirror, double From);
	void Jump(FMove& Move, double To);
	void Meet(FMove& Move, int32 Part, double Late);
	void Advance(FMove& Move, const FSimState& State, int32 Index, double Seconds);
	void Follow(const FSimState& State);
	void Listen(const FSimState& State);
	void Watch(const FSimState& State, int32 Index);
	void Lunge(const FSimState& State, int32 Index);
	void Sample(FMove& Move) const;

	const FMotionBank* Bank;
	TArray<FMove> Moves;
	TArray<FVector> Roots;
	TArray<double> Speeds;
	/** The same with its direction. */
	TArray<FVector> Paces;
	int32 LastTick = INDEX_NONE;
	int32 LastOwner = INDEX_NONE;
	FVector LastBall = FVector::ZeroVector;
	FVector BallSpeed = FVector::ZeroVector;
	/** Evened out over a few states: a dribbled ball goes by fits and starts. */
	FVector BallPace = FVector::ZeroVector;
};
