#pragma once

#include "CoreMinimal.h"

struct FSimState;

/**
 * Follows the ball and the selected player from behind the +Z goal, so the
 * arrow keys keep their meaning in both halves. Works in simulator axes.
 */
class FLiveCamera
{
public:
	enum class EView : uint8
	{
		/** Low and close, in perspective. */
		Broadcast,
		/** High and flat: the picture of the Godot client. */
		Overhead,
	};

	void Reset() { LastTick = INDEX_NONE; }
	void Use(EView InView);
	EView View() const { return Mode; }
	void Update(const FSimState& State, double InAspect);

	/** Where a point appears: -1 to 1 from left to right and from bottom to top. */
	FVector2D Project(const FVector& Point) const;
	FVector Location() const;
	/** Downwards, in degrees. */
	double Pitch() const;
	/** Horizontal, in degrees. */
	double FieldOfView() const;
	/** Width of the flat picture in metres. */
	double Width() const;

	/** The part of the picture the ball never leaves. */
	static constexpr double SafeX = 0.82;
	static constexpr double SafeY = 0.76;

private:
	double TanX() const;
	double TanY() const { return TanX() / Aspect; }
	double Depth(const FVector& Point) const;
	void Keep(const FVector& Point, double WideX = SafeX, double WideY = SafeY);

	EView Mode = EView::Broadcast;
	FVector Focus = FVector::ZeroVector;
	FVector Previous = FVector::ZeroVector;
	FVector Lead = FVector::ZeroVector;
	double Distance = 32;
	double Aspect = 16. / 9.;
	int32 LastTick = INDEX_NONE;
};
