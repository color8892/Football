#pragma once

#include "CoreMinimal.h"

/** One player as the simulator sends it. Metres, simulator axes. */
struct FSimPlayer
{
	/** Head, chest, pelvis, left and right toe, left and right wrist. */
	FVector Points[7];
	FVector Face = FVector(0, 0, -1);
	double Boot = 0;
	FString Phase;
	/** 16 solved joints, or none: then elbows, hips and knees are up to the client. */
	TArray<FVector> Joints;
};

struct FSimEvent
{
	int32 Tick = 0;
	FString Kind;
};

/** One reply of football-cli --live. */
struct FSimState
{
	int32 Tick = 0;
	int32 Seconds = 0;
	int32 TeamSize = 0;
	double HalfWidth = 0;
	double HalfLength = 0;
	/** The direction blue attacks along z. */
	double AttackZ = -1;
	int32 Selected = INDEX_NONE;
	int32 Owner = INDEX_NONE;
	int32 Score[2] = {0, 0};
	bool bDone = false;
	FVector Ball = FVector::ZeroVector;
	FQuat BallRotation = FQuat::Identity;
	TArray<FSimPlayer> Players;
	TArray<FSimEvent> Events;

	/** False with a reason when the line is no complete state. */
	static bool Parse(TConstArrayView<uint8> Line, FSimState& Out, FString& Error);
};
