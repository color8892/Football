#pragma once

#include "CoreMinimal.h"
#include "GameFramework/PlayerController.h"
#include "Play/LiveInput.h"
#include "LiveController.generated.h"

/** Hands every key, button and stick to FLiveInput in the order of the presses, also within one picture. */
UCLASS()
class ALiveController : public APlayerController
{
	GENERATED_BODY()

public:
	virtual bool InputKey(const FInputKeyEventArgs& Params) override;
	virtual void FlushPressedKeys() override;

	FLiveInput Pad;
	/** The player used a gamepad last, so hints name its buttons. */
	bool bPad = false;
};
