#pragma once

#include "CoreMinimal.h"
#include "InputCoreTypes.h"

/**
 * Keys in, one command per simulation step out. A tap between two steps still
 * counts. Gamepads and everything else of live_input.gd follow in U2.
 */
class FLiveInput
{
public:
	/** True when the key means something here. */
	bool Key(const FKey& Key, bool bDown);
	void Reset();
	/** The command for the next step, as a line of JSON. */
	FString Sample(double Delta);
	double Charge() const { return Charged; }

private:
	struct FKick
	{
		FString Action;
		double Power;
		FVector2D Direction;
		FVector2D Aim;
		bool bSprint;
	};

	FVector2D Direction() const;
	FVector2D Aim() const;
	bool Held(const FKey& Key) const { return Down.Contains(Key); }
	bool Sprints() const { return Held(EKeys::LeftShift) || Held(EKeys::RightShift); }
	void Queue(const FString& Action, double Power);

	TSet<FKey> Down;
	TArray<FKick> Kicks;
	FKey Charging;
	FVector2D Tap = FVector2D::ZeroVector;
	double Charged = 0;
	bool bJump = false;
	bool bSwitch = false;
};
