#pragma once

#include "CoreMinimal.h"

/** How much the picture may cost. Measured in docs/UE59-移植計畫.md. */
namespace FootBallQuality
{
	enum class ELevel : uint8
	{
		/** 60 pictures a second in 1080p on a small card: no Lumen. */
		Medium,
		/** Lumen for stronger cards. */
		High,
		/** For stills and slow motion, whatever it takes. */
		Cinematic
	};

	/** From -Quality=medium, high or cinematic. Anything else is medium. */
	ELevel Chosen(const TCHAR* CommandLine);
	const TCHAR* Name(ELevel Level);
	/** Console variables and their values. Every level sets the same ones. */
	TConstArrayView<TPair<const TCHAR*, float>> Settings(ELevel Level);
	void Apply(ELevel Level);
}
