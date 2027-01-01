#include "Play/LiveController.h"

#include "Engine/World.h"
#include "Play/LiveGameMode.h"

bool ALiveController::InputKey(const FInputKeyEventArgs& Params)
{
	ALiveGameMode* Mode = GetWorld()->GetAuthGameMode<ALiveGameMode>();
	const int32 Device = Params.InputDevice.GetId();
	const bool bPressed = Params.Event == IE_Pressed;
	bool bUsed = false;
	if (Params.Key.IsAnalog())
	{
		bUsed = Pad.Axis(Params.Key, Params.AmountDepressed, Device);
	}
	else if (bPressed || Params.Event == IE_Released)
	{
		if (bPressed)
		{
			bPad = Params.Key.IsGamepadKey();
		}
		// An open menu takes the presses. Releases are harmless: nothing is held.
		bUsed = bPressed && Mode && Mode->Menu(Params.Key);
		if (!bUsed)
		{
			bUsed = Pad.Key(Params.Key, bPressed, Device);
			if (!bUsed && bPressed && Mode)
			{
				bUsed = Mode->Command(Params.Key);
			}
		}
	}
	return Super::InputKey(Params) || bUsed;
}

/** The window lost the keyboard: no key may stay down. */
void ALiveController::FlushPressedKeys()
{
	Super::FlushPressedKeys();
	Pad.Reset();
}
