#pragma once

#include "CoreMinimal.h"

class FLiveCamera;
struct FSimEvent;
struct FSimState;

/** What the display says about a state, apart from how it looks. */
namespace FootBallNotes
{
	/** 藍 3 號 */
	FString Who(int32 Player, int32 TeamSize);
	/** Empty for events that are not announced. */
	FString News(const FSimEvent& Event);
	FString Possession(const FSimState& State);
	FString Result(const FSimState& State);
	FString Clock(const FSimState& State);
	/** The lines of F3: title first. Two when the model is off, else four. Empty without a model. */
	TArray<FString> Pair(const FSimState& State, const FString& LastHeader);
	FString Dribble(const FSimState& State);

	/** Where to point when the selected player is out of the picture, and what is worth a hint. */
	struct FGuide
	{
		enum class ETip : uint8 { Usual, Cross, Header };
		bool bPin = false;
		int32 Number = 0;
		/** -1 to 1, right and up. */
		FVector2D Pin = FVector2D::ZeroVector;
		ETip Tip = ETip::Usual;
	};
	FGuide Guide(const FSimState& State, const FLiveCamera& Camera);
	FString Hint(FGuide::ETip Tip, bool bPad);
}
