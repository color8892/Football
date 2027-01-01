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
	/** 1 stands firmly, 0 falls. */
	double Balance = 1;
	/** What the body does on its own: step, air, fall, brace or rise. Empty otherwise. */
	FString Drive;
	/** 16 solved joints, or none: then elbows, hips and knees are up to the client. */
	TArray<FVector> Joints;
};

struct FSimEvent
{
	int32 Tick = 0;
	FString Kind;
	int32 Team = 0;
	int32 Player = INDEX_NONE;
	/** What a goal counts. */
	int32 Points = 1;
};

/** Somebody touched the ball. */
struct FSimContact
{
	FString Action;
	int32 Player = INDEX_NONE;
	/** Which of the seven marks of the player met it, or none of them. */
	int32 Part = INDEX_NONE;
	int32 Tick = 0;
	/** Speed of the ball, in metres a second. */
	double Before = 0;
	double After = 0;
};

/** Who of each side goes for a ball that came loose. */
struct FSimPursuit
{
	int32 Tick = 0;
	int32 Reaction = 0;
	int32 Runners[2] = {INDEX_NONE, INDEX_NONE};
};

/** What a player has decided to do with the ball and has not done yet. */
struct FSimCue
{
	int32 Player = INDEX_NONE;
	/** A kind of kick, a kind of restart, or the way to meet a high ball. */
	FString Act;
	/** Tick of the decision. */
	int32 Since = 0;
	/** Tick at which the ball is met. None for a kick that waits for the foot to get there. */
	TOptional<int32> Due;
};

/** What a trained model decided last. Absent unless the match was started with one. */
struct FSimAdvice
{
	bool bPresent = false;
	bool bOn = false;
	/** Why it is off. */
	FString Reason;
	/** The last decision, or nobody. */
	int32 Player = INDEX_NONE;
	int32 Choice = 0;
	FString Kind;
	/** Who carries it out now. */
	int32 Runner = INDEX_NONE;
	bool bAirborne = false;
	/** Where the ball comes down: x, z and seconds from now. */
	TOptional<FVector> Landing;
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
	TArray<FSimContact> Contacts;
	/** First touches of a ball that somebody brings under control. Sent in every mode. */
	TArray<FSimContact> Touches;
	TArray<FSimPursuit> Pursuits;
	/** Empty from a simulator built before these were sent. */
	TArray<FSimCue> Cues;
	/** How fresh each player is, 0 to 1. */
	TArray<double> Energy;
	FSimAdvice Pair;
	FSimAdvice Dribble;

	/** False with a reason when the line is no complete state. */
	static bool Parse(TConstArrayView<uint8> Line, FSimState& Out, FString& Error);
};
