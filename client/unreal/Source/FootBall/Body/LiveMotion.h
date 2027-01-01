#pragma once

#include "CoreMinimal.h"

struct FSimPlayer;

/**
 * One recorded stride. Single precision as in Godot: near ties between two strides
 * are common, and deciding one differently shows for a second.
 * Joint order as in tools/bake_motion.gd, +Z ahead, in metres.
 */
struct FMotionClip
{
	FString Name;
	/** Travel of the recording: metres per second and where to, seen from the player. */
	double Speed = 0;
	FVector3f Direction = FVector3f::ZeroVector;
	/** Samples per second. */
	double Rate = 0;
	/** The last sample closes the stride and is left out of Feet and Swing. */
	TArray<TArray<FVector3f>> Poses;
	TArray<FVector3f> Feet;
	TArray<FVector3f> Swing;
	/** Starts, stops and turns: played once, with its own travel in every sample. */
	TArray<FVector3f> Ways;
	bool IsOnce() const { return !Ways.IsEmpty(); }
};

/** The clips of tools/export_motion.gd. They are local, so there may be none. */
struct FMotionBank
{
	/** Running, which is searched by speed, direction and feet. */
	TArray<FMotionClip> Clips;
	/** Everything else, by name. Of these only Name, Rate and Poses are filled. */
	TMap<FString, FMotionClip> Actions;

	/** Strides are chosen for no more than this speed: about that of the fastest. */
	double Fastest = 4.4;

	static FString DefaultFile();
	static FString EngineFile();
	static FString BricksFile();
	static FString SampleFile();
	static bool Load(const FString& File, FMotionBank& Out);
	/**
	 * Adds the strides of tools/export_engine_motion.ps1, which come with Unreal, the running of
	 * tools/export_sample_motion.ps1 or the actions of tools/motionbricks/client.py. Returns how
	 * many strides.
	 */
	int32 Add(const FString& File);
	/**
	 * Read once. Null without the file or with -NoLiveMotion. Has the running of the sample too, or
	 * without it the strides of the engine. -NoSample, -NoEngineMotion and -NoBricks leave those out.
	 */
	static const FMotionBank* Default();

private:
	static bool Read(const FString& File, TMap<FString, FMotionClip>& Strides, TMap<FString, FMotionClip>& Actions);
};

/**
 * Finds the recorded stride that fits how a player moves now. It knows only the
 * past. The result bends arms and knees; the simulator keeps everything else.
 */
class FLiveMotion
{
public:
	explicit FLiveMotion(const FMotionBank& InBank) : Bank(&InBank) {}
	void Update(const FSimPlayer& Player, const FVector& Root, const FVector& Face, int32 Tick);
	void Choose(double Speed, const FVector3f& Direction, const FVector3f& Feet);

	const FMotionBank* Bank;
	const FMotionClip* Clip = nullptr;
	double Cursor = 0;
	/** How far the feet of the stride are from those of the simulator, as they are compared. */
	double Miss = 0;
	/** How much of the recording shows, 0 to 0.72. */
	double Weight = 0;
	TArray<FVector3f> Pose;

private:
	void Reset();

	int32 LastTick = -1;
	FVector3f LastRoot = FVector3f::ZeroVector;
	FVector3f Velocity = FVector3f::ZeroVector;
	int32 SearchIn = 0;
};
