#include "Play/LiveController.h"

#include "Engine/World.h"
#include "Play/LiveGameMode.h"

bool ALiveController::InputKey(const FInputKeyEventArgs& Params)
{
	const bool bUsed = (Params.Event == IE_Pressed || Params.Event == IE_Released)
		&& Pad.Key(Params.Key, Params.Event == IE_Pressed);
	if (!bUsed && Params.Event == IE_Pressed)
	{
		if (ALiveGameMode* Mode = GetWorld()->GetAuthGameMode<ALiveGameMode>())
		{
			Mode->Command(Params.Key);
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
