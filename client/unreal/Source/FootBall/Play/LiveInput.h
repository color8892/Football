#pragma once

#include "CoreMinimal.h"
#include "InputCoreTypes.h"

/**
 * Keys, buttons and sticks in, one command per simulation step out. Follows
 * live_input.gd: charges use simulation time, a tap between two steps still
 * counts, and only the device used last has a say.
 */
class FLiveInput
{
public:
	static constexpr int32 Keyboard = -1;
	/** The simulator reads less than this as no direction. */
	static constexpr double WalkMin = 0.125;

	/** True when the key means something here. */
	bool Key(const FKey& Key, bool bDown, int32 Device = Keyboard);
	/** Sticks and triggers, as the engine sends them: up is positive. */
	bool Axis(const FKey& Key, double Value, int32 Device);
	void Disconnect(int32 Device);
	void Reset();
	/** The command for the next step, as a line of JSON. */
	FString Sample(double Delta);
	double Charge() const { return Charged; }
	/** Nothing is asked of the player: no direction, kick, jump or change. */
	bool IsIdle() const;
	bool TakePause();
	bool TakeBack();

private:
	struct FKick
	{
		FString Action;
		double Power;
		FVector2D Direction;
		FVector2D Aim;
		bool bSprint;
	};

	void Select(int32 Device);
	void Button(const FKey& Key, bool bDown);
	FVector2D Digital() const;
	FVector2D Direction() const;
	FVector2D Aim() const;
	bool Held(const FKey& Key) const { return Down.Contains(Key); }
	bool Sprints() const { return bRightTrigger || Held(EKeys::LeftShift) || Held(EKeys::RightShift); }
	void Queue(const FString& Action, double Power);

	int32 Active = Keyboard;
	TSet<FKey> Down;
	/** The raw left stick of every gamepad, also of those not in use. */
	TMap<int32, FVector2D> Sticks;
	TArray<FKick> Kicks;
	FKey Charging;
	FString Kind;
	FVector2D Stick = FVector2D::ZeroVector;
	FVector2D AimStick = FVector2D::ZeroVector;
	FVector2D Tap = FVector2D::ZeroVector;
	double Charged = 0;
	bool bLeftTrigger = false;
	bool bRightTrigger = false;
	bool bChord = false;
	bool bJump = false;
	bool bSwitch = false;
	bool bPause = false;
	bool bBack = false;
};
