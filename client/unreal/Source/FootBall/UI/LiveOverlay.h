#pragma once

#include "CoreMinimal.h"
#include "Widgets/SCompoundWidget.h"

struct FSimState;
class STextBlock;

/** Score, clock, charge and one message. The full display follows in U2. */
class SLiveOverlay : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SLiveOverlay) {}
	SLATE_END_ARGS()

	void Construct(const FArguments&);
	void Show(const FSimState& State, double Charge);
	void Message(const FString& Text);

private:
	TSharedPtr<STextBlock> Score;
	TSharedPtr<STextBlock> Centre;
	TSharedPtr<STextBlock> Power;
};
