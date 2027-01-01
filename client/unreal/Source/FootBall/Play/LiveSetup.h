#pragma once

#include "CoreMinimal.h"

/** Where a practice of crosses begins, or nowhere for a whole match. */
enum class ELiveWing : uint8 { None, Left, Right };

/** What is played next: the choices of the front page and the line that starts the simulator with them. */
struct FLiveSetup
{
	/** The set of aerial reads for live play. */
	static constexpr int32 AerialSet = 317;

	ELiveWing Wing = ELiveWing::None;
	/** 0 is off. */
	int32 Aerial = 0;
	bool bSquareUp = false;
	bool bPair = false;
	bool bDribble = false;
	FString PairFile = BesideProgram(TEXT("pair.bin"), TEXT("target/a202/pair.bin"));
	FString DribbleFile = BesideProgram(TEXT("carry.bin"), TEXT("target/a205/carry.bin"));

	/** -Wing=left -AerialAI[=317] -SquareUp -Pair[=FILE] -Dribble[=FILE], as on the command line of the Godot client. */
	void Read(const TCHAR* CommandLine);
	/** Squaring up builds on the aerial reads, so it brings them and goes off with them. */
	void ToggleAerial();
	void ToggleSquareUp();
	bool HasPair() const;
	bool HasDribble() const;
	/** The other side of the pitch. Nothing in a match. */
	void SwapWing();
	int32 Seconds() const { return Wing == ELiveWing::None ? 120 : 20; }
	/** The same words in the same order as live_match.gd. */
	FString Arguments(int32 InSeconds, int32 Seed, const FString& Replay = FString()) const;

	/** In a packaged game the simulator and its models lie in Simulator, else where the repository builds them. */
	static FString BesideProgram(const TCHAR* Packaged, const TCHAR* Repository);
	/** target/played of the repository, where the Godot client looks. A packaged game uses the data folder of the user. */
	static FString ReplayFolder();
	static FString ReplayName();
};
