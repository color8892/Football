#pragma once

#include "CoreMinimal.h"
#include "Play/LiveSetup.h"
#include "Widgets/SCompoundWidget.h"

/** The front page: a match, crosses from either wing, and what the players may use. */
class SHome : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SHome) {}
		/** Shown and changed here. Has to outlive the page. */
		SLATE_ARGUMENT(FLiveSetup*, Setup)
		SLATE_EVENT(FSimpleDelegate, OnPlay)
		SLATE_EVENT(FSimpleDelegate, OnLeave)
	SLATE_END_ARGS()

	void Construct(const FArguments& Args);
	/** For keys and gamepads: right and down are positive. */
	void Move(int32 Right, int32 Down);
	void Press();

private:
	struct FItem
	{
		int32 Row;
		/** The middle, to find the nearest one in the next row. */
		float Middle;
		TFunction<FString()> Text;
		FString About;
		TFunction<void()> Act;
		TFunction<bool()> Lit;
		bool bReady = true;
	};

	void Play(ELiveWing Wing);

	FLiveSetup* Setup = nullptr;
	FSimpleDelegate OnPlay, OnLeave;
	TArray<FItem> Items;
	int32 Chosen = 0;
};
