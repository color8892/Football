#include "Play/LiveSetup.h"

#include "HAL/FileManager.h"
#include "HAL/PlatformProcess.h"
#include "HAL/PlatformTime.h"
#include "Misc/CommandLine.h"
#include "Misc/DateTime.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"

namespace
{
	FString Repository()
	{
		return FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / TEXT("../.."));
	}

	bool InRepository()
	{
		return FPaths::FileExists(Repository() / TEXT("Cargo.toml"));
	}

	/** -Name or -Name=VALUE. */
	bool Given(const TCHAR* Line, const TCHAR* Name, FString& Value)
	{
		return FParse::Value(Line, *(FString(TEXT("-")) + Name + TEXT("=")), Value) || FParse::Param(Line, Name);
	}

	FString Quoted(const FString& Path)
	{
		return Path.Contains(TEXT(" ")) ? TEXT("\"") + Path + TEXT("\"") : Path;
	}
}

FString FLiveSetup::BesideProgram(const TCHAR* Packaged, const TCHAR* Built)
{
	return InRepository() ? Repository() / Built
		: FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / TEXT("Simulator") / Packaged);
}

FString FLiveSetup::ReplayFolder()
{
	FString Folder;
	if (FParse::Value(FCommandLine::Get(), TEXT("-Replays="), Folder))
	{
		return FPaths::ConvertRelativePathToFull(Folder);
	}
	return InRepository() ? Repository() / TEXT("target/played")
		: FString(FPlatformProcess::UserSettingsDir()) / TEXT("FootBall/Replays");
}

FString FLiveSetup::ReplayName()
{
	return FString::Printf(TEXT("live-%lld-%u.json"), FDateTime::UtcNow().ToUnixTimestamp(), FPlatformTime::Cycles());
}

void FLiveSetup::Read(const TCHAR* Line)
{
	FString Value;
	if (Given(Line, TEXT("Wing"), Value))
	{
		Wing = Value == TEXT("left") ? ELiveWing::Left : ELiveWing::Right;
	}
	Value.Reset();
	if (Given(Line, TEXT("AerialAI"), Value))
	{
		Aerial = Value.IsEmpty() ? AerialSet : FMath::Max(0, FCString::Atoi(*Value));
	}
	if (FParse::Param(Line, TEXT("SquareUp")))
	{
		bSquareUp = true;
		Aerial = Aerial > 0 ? Aerial : AerialSet;
	}
	Value.Reset();
	if (Given(Line, TEXT("Pair"), Value))
	{
		bPair = true;
		PairFile = Value.IsEmpty() ? PairFile : Value;
	}
	Value.Reset();
	if (Given(Line, TEXT("Dribble"), Value))
	{
		bDribble = true;
		DribbleFile = Value.IsEmpty() ? DribbleFile : Value;
	}
}

void FLiveSetup::ToggleAerial()
{
	Aerial = Aerial > 0 ? 0 : AerialSet;
	bSquareUp &= Aerial > 0;
}

void FLiveSetup::ToggleSquareUp()
{
	bSquareUp = !bSquareUp;
	if (bSquareUp && Aerial <= 0)
	{
		Aerial = AerialSet;
	}
}

bool FLiveSetup::HasPair() const { return FPaths::FileExists(PairFile); }

bool FLiveSetup::HasDribble() const { return FPaths::FileExists(DribbleFile); }

void FLiveSetup::SwapWing()
{
	Wing = Wing == ELiveWing::Left ? ELiveWing::Right : Wing == ELiveWing::Right ? ELiveWing::Left : ELiveWing::None;
}

FString FLiveSetup::Arguments(int32 InSeconds, int32 Seed, const FString& Replay) const
{
	FString Line = FString::Printf(TEXT("--live --match 11 --seconds %d --seed %d --blue wide --red balanced"), InSeconds, Seed);
	if (Aerial > 0)
	{
		// Implies --composure and everything below it.
		Line += FString::Printf(TEXT(" --aerial-ai %d"), Aerial);
		Line += bSquareUp ? TEXT(" --square-up") : TEXT("");
	}
	else if (bPair || bDribble)
	{
		Line += TEXT(" --composure");
	}
	else if (Wing != ELiveWing::None)
	{
		Line += TEXT(" --contact-physics");
	}
	if (bPair)
	{
		Line += TEXT(" --pair ") + Quoted(PairFile);
	}
	if (bDribble)
	{
		Line += TEXT(" --dribble ") + Quoted(DribbleFile);
	}
	if (Wing != ELiveWing::None)
	{
		Line += Wing == ELiveWing::Left ? TEXT(" --wing-start left") : TEXT(" --wing-start right");
	}
	if (!Replay.IsEmpty())
	{
		Line += TEXT(" --replay ") + Quoted(Replay);
	}
	return Line;
}
