#pragma once

#include "Async/ParallelFor.h"
#include "Misc/AutomationTest.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Sim/SimState.h"

#if WITH_DEV_AUTOMATION_TESTS

/** Matches recorded from the simulator, for the tests. */
namespace Recordings
{
	inline constexpr EAutomationTestFlags Flags =
		EAutomationTestFlags::EditorContext | EAutomationTestFlags::ClientContext | EAutomationTestFlags::EngineFilter;
	/** The matches of tools/record_live.py. */
	inline const TCHAR* const Cases[] = {TEXT("plain-30"), TEXT("aerial-120"), TEXT("wing-20"), TEXT("duel-120"), TEXT("saves-120")};

	inline FString Recorded(const TCHAR* Kind, const TCHAR* Case, const TCHAR* End)
	{
		return FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / TEXT("../../target/ue")) / Kind + Case + End;
	}

	inline bool States(const TCHAR* Case, TArray<FSimState>& Out)
	{
		TArray<uint8> Raw;
		if (!FFileHelper::LoadFileToArray(Raw, *Recorded(TEXT("live-"), Case, TEXT(".out.jsonl"))))
		{
			return false;
		}
		TArray<TConstArrayView<uint8>> Lines;
		for (int32 From = 0, I = 0; I < Raw.Num(); ++I)
		{
			if (Raw[I] == '\n')
			{
				Lines.Emplace(Raw.GetData() + From, I - From);
				From = I + 1;
			}
		}
		Out.SetNum(Lines.Num());
		TAtomic<bool> bGood(true);
		ParallelFor(Lines.Num(), [&](int32 I)
		{
			FString Error;
			if (!FSimState::Parse(Lines[I], Out[I], Error))
			{
				bGood = false;
			}
		});
		return bGood && !Out.IsEmpty();
	}
}

#endif
