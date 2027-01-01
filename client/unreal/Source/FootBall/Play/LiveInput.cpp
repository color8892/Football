#include "Play/LiveInput.h"

#include <utility>

namespace
{
	constexpr double ChargeSeconds = 0.75;
	constexpr double DeadZone = 0.18;
	constexpr double StickRelease = 0.16;
	constexpr double AimDead = 0.35;

	const TCHAR* KickOf(const FKey& Key)
	{
		return Key == EKeys::J ? TEXT("pass")
			: Key == EKeys::K ? TEXT("shot")
			: Key == EKeys::L ? TEXT("cross")
			: Key == EKeys::I ? TEXT("long")
			: Key == EKeys::U ? TEXT("through")
			: nullptr;
	}

	bool Steers(const FKey& Key)
	{
		return Key == EKeys::W || Key == EKeys::A || Key == EKeys::S || Key == EKeys::D
			|| Key == EKeys::Up || Key == EKeys::Left || Key == EKeys::Down || Key == EKeys::Right;
	}

	bool Aims(const FKey& Key)
	{
		return Key == EKeys::Z || Key == EKeys::C || Key == EKeys::V || Key == EKeys::X;
	}

	/** The key with the same meaning. */
	FKey KeyOf(const FKey& PadButton)
	{
		static const TMap<FKey, FKey> Map = {
			{EKeys::Gamepad_FaceButton_Bottom, EKeys::J}, {EKeys::Gamepad_FaceButton_Right, EKeys::K},
			{EKeys::Gamepad_FaceButton_Left, EKeys::L}, {EKeys::Gamepad_FaceButton_Top, EKeys::U},
			{EKeys::Gamepad_RightThumbstick, EKeys::E}, {EKeys::Gamepad_RightShoulder, EKeys::LeftShift},
			{EKeys::Gamepad_LeftShoulder, EKeys::Q}, {EKeys::Gamepad_Special_Right, EKeys::Escape},
			{EKeys::Gamepad_Special_Left, EKeys::BackSpace}, {EKeys::Gamepad_DPad_Left, EKeys::Left},
			{EKeys::Gamepad_DPad_Right, EKeys::Right}, {EKeys::Gamepad_DPad_Up, EKeys::Up},
			{EKeys::Gamepad_DPad_Down, EKeys::Down}};
		const FKey* Found = Map.Find(PadButton);
		return Found ? *Found : FKey();
	}

	const TCHAR* Bool(bool bValue)
	{
		return bValue ? TEXT("true") : TEXT("false");
	}
}

void FLiveInput::Reset()
{
	*this = FLiveInput();
}

void FLiveInput::Select(int32 Device)
{
	if (Active != Device)
	{
		Reset();
		Active = Device;
	}
}

void FLiveInput::Disconnect(int32 Device)
{
	Sticks.Remove(Device);
	if (Device == Active)
	{
		Reset();
	}
}

bool FLiveInput::TakePause()
{
	return std::exchange(bPause, false);
}

bool FLiveInput::TakeBack()
{
	return std::exchange(bBack, false);
}

/** +X is right, +Y is down the screen: the x and z of a command. */
FVector2D FLiveInput::Digital() const
{
	const auto Pair = [this](const FKey& A, const FKey& B, const FKey& C, const FKey& D)
	{
		return double(Held(A) || Held(B)) - double(Held(C) || Held(D));
	};
	return FVector2D(Pair(EKeys::D, EKeys::Right, EKeys::A, EKeys::Left),
		Pair(EKeys::S, EKeys::Down, EKeys::W, EKeys::Up)).GetSafeNormal();
}

FVector2D FLiveInput::Direction() const
{
	const FVector2D Now = Digital();
	return !Now.IsZero() ? Now : !Tap.IsZero() ? Tap : Stick;
}

FVector2D FLiveInput::Aim() const
{
	const FVector2D Keys(double(Held(EKeys::C)) - double(Held(EKeys::Z)), double(Held(EKeys::V)) - double(Held(EKeys::X)));
	return Keys.IsZero() && AimStick.Size() > AimDead ? AimStick : Keys;
}

bool FLiveInput::IsIdle() const
{
	return Direction().IsZero() && !Charging.IsValid() && Kicks.IsEmpty() && !bJump && !bSwitch;
}

void FLiveInput::Queue(const FString& Action, double Power)
{
	// Keep the aim of the moment of release. Movement may change before the next step.
	Kicks.Add({Action, Power, Direction(), Action == TEXT("shot") ? Aim() : FVector2D::ZeroVector, Sprints()});
	Tap = FVector2D::ZeroVector;
}

bool FLiveInput::Key(const FKey& Key, bool bDown, int32 Device)
{
	FKey Meaning = Key;
	if (Key.IsGamepadKey())
	{
		Meaning = KeyOf(Key);
	}
	else
	{
		Device = Keyboard;
		if (Key == EKeys::P)
		{
			Meaning = EKeys::Escape;
		}
	}
	if (!Meaning.IsValid() || !(KickOf(Meaning) || Steers(Meaning) || Aims(Meaning)
		|| Meaning == EKeys::LeftShift || Meaning == EKeys::RightShift || Meaning == EKeys::E
		|| Meaning == EKeys::SpaceBar || Meaning == EKeys::Q || Meaning == EKeys::Escape || Meaning == EKeys::BackSpace))
	{
		return false;
	}
	if (bDown)
	{
		Select(Device);
	}
	if (Device == Active)
	{
		Button(Meaning, bDown);
	}
	return true;
}

void FLiveInput::Button(const FKey& Key, bool bDown)
{
	if (Held(Key) == bDown)
	{
		return;
	}
	if (!bDown)
	{
		Down.Remove(Key);
		if (Key == Charging)
		{
			Queue(Kind, FMath::Lerp(0.30, 1.0, Charged));
			Charging = FKey();
			Charged = 0;
		}
		else if (Key == EKeys::Q && Active != Keyboard)
		{
			// Decided on release, so that LB with X never switches the player.
			bSwitch |= !bChord;
			bChord = false;
		}
		return;
	}
	Down.Add(Key);
	if (Steers(Key))
	{
		Tap = Digital();
	}
	else if (const TCHAR* Kick = KickOf(Key))
	{
		const bool bLong = Active != Keyboard && Key == EKeys::L && Held(EKeys::Q);
		bChord |= bLong;
		if (!Charging.IsValid())
		{
			Charging = Key;
			Kind = bLong ? TEXT("long") : Kick;
		}
	}
	else if (Key == EKeys::E)
	{
		Queue(TEXT("knock"), 1.);
	}
	else if (Key == EKeys::Q)
	{
		bSwitch |= Active == Keyboard;
	}
	else if (Key == EKeys::SpaceBar)
	{
		bJump = true;
	}
	else if (Key == EKeys::Escape)
	{
		bPause = true;
	}
	else if (Key == EKeys::BackSpace)
	{
		bBack = true;
	}
}

bool FLiveInput::Axis(const FKey& Key, double Value, int32 Device)
{
	if (!FMath::IsFinite(Value))
	{
		return false;
	}
	if (Key == EKeys::Gamepad_LeftX || Key == EKeys::Gamepad_LeftY)
	{
		// Both parts of a diagonal may be below the threshold, so judge the whole.
		FVector2D Raw = Sticks.FindRef(Device, FVector2D::ZeroVector);
		if (Key == EKeys::Gamepad_LeftX)
		{
			Raw.X = FMath::Clamp(Value, -1., 1.);
		}
		else
		{
			Raw.Y = -FMath::Clamp(Value, -1., 1.);
		}
		const double Radius = Raw.Size();
		const double Threshold = Device == Active && !Stick.IsZero() ? StickRelease : DeadZone;
		if (Radius > Threshold)
		{
			Select(Device);
		}
		Sticks.Add(Device, Raw);
		if (Device == Active)
		{
			// Fine control at walking pace, and still full speed at the edge.
			const double T = FMath::Clamp((Radius - DeadZone) / (1. - DeadZone), 0., 1.);
			Stick = Radius > Threshold ? Raw / Radius * (WalkMin + T * (0.625 + 0.25 * T)) : FVector2D::ZeroVector;
		}
		return true;
	}
	if (Key == EKeys::Gamepad_RightX || Key == EKeys::Gamepad_RightY)
	{
		// Never takes over: resting thumbs drift.
		if (Device == Active)
		{
			(Key == EKeys::Gamepad_RightX ? AimStick.X : AimStick.Y) = FMath::Clamp(Value, -1., 1.);
		}
		return true;
	}
	if (Key == EKeys::Gamepad_LeftTriggerAxis || Key == EKeys::Gamepad_RightTriggerAxis)
	{
		if (Value >= 0.55)
		{
			Select(Device);
		}
		if (Device == Active)
		{
			// Released later than pressed, so that a trembling finger counts once.
			bool& bHeld = Key == EKeys::Gamepad_LeftTriggerAxis ? bLeftTrigger : bRightTrigger;
			const bool bNow = Value >= (bHeld ? 0.35 : 0.55);
			bJump |= Key == EKeys::Gamepad_LeftTriggerAxis && bNow && !bHeld;
			bHeld = bNow;
		}
		return true;
	}
	return false;
}

FString FLiveInput::Sample(double Delta)
{
	if (Charging.IsValid() && FMath::IsFinite(Delta))
	{
		Charged = FMath::Min(1., Charged + FMath::Max(Delta, 0.) / ChargeSeconds);
	}
	FKick Kick{FString(), 0., Direction(), FVector2D::ZeroVector, Sprints()};
	if (!Kicks.IsEmpty())
	{
		Kick = Kicks[0];
		Kicks.RemoveAt(0);
	}
	FString Line = FString::Printf(
		TEXT("{\"x\":%.6f,\"z\":%.6f,\"sprint\":%s,\"action\":\"%s\",\"jump\":%s,\"switch\":%s,\"power\":%.6f"),
		Kick.Direction.X, Kick.Direction.Y, Bool(Kick.bSprint), *Kick.Action, Bool(bJump), Bool(bSwitch), Kick.Power);
	// Left out when neutral, as older simulators expect.
	if (!Kick.Aim.IsZero())
	{
		Line += FString::Printf(TEXT(",\"aim_x\":%.6f,\"aim_y\":%.6f"), Kick.Aim.X, Kick.Aim.Y);
	}
	bJump = false;
	bSwitch = false;
	Tap = FVector2D::ZeroVector;
	return Line + TEXT("}");
}
