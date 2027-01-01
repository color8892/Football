#include "Play/LiveInput.h"

namespace
{
	constexpr double ChargeSeconds = 0.75;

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

	const TCHAR* Bool(bool bValue)
	{
		return bValue ? TEXT("true") : TEXT("false");
	}
}

void FLiveInput::Reset()
{
	*this = FLiveInput();
}

/** +X is right, +Y is down the screen: the x and z of a command. */
FVector2D FLiveInput::Direction() const
{
	const auto Axis = [this](const FKey& A, const FKey& B, const FKey& C, const FKey& D)
	{
		return double(Held(A) || Held(B)) - double(Held(C) || Held(D));
	};
	const FVector2D Now(Axis(EKeys::D, EKeys::Right, EKeys::A, EKeys::Left),
		Axis(EKeys::S, EKeys::Down, EKeys::W, EKeys::Up));
	return Now.IsZero() ? Tap : Now.GetSafeNormal();
}

FVector2D FLiveInput::Aim() const
{
	return FVector2D(double(Held(EKeys::C)) - double(Held(EKeys::Z)), double(Held(EKeys::V)) - double(Held(EKeys::X)));
}

void FLiveInput::Queue(const FString& Action, double Power)
{
	// Keep the aim of the moment of release. Movement may change before the next step.
	Kicks.Add({Action, Power, Direction(), Action == TEXT("shot") ? Aim() : FVector2D::ZeroVector, Sprints()});
	Tap = FVector2D::ZeroVector;
}

bool FLiveInput::Key(const FKey& Key, bool bDown)
{
	const TCHAR* Kick = KickOf(Key);
	const bool bSteers = Steers(Key);
	if (!Kick && !bSteers && !Aims(Key) && Key != EKeys::LeftShift && Key != EKeys::RightShift
		&& Key != EKeys::E && Key != EKeys::SpaceBar && Key != EKeys::Q)
	{
		return false;
	}
	if (Down.Contains(Key) == bDown)
	{
		return true;
	}
	if (!bDown)
	{
		Down.Remove(Key);
		if (Key == Charging)
		{
			Queue(Kick, FMath::Lerp(0.30, 1.0, Charged));
			Charging = FKey();
			Charged = 0;
		}
		return true;
	}
	Down.Add(Key);
	if (bSteers)
	{
		Tap = FVector2D::ZeroVector;
		Tap = Direction();
	}
	else if (Kick)
	{
		if (!Charging.IsValid())
		{
			Charging = Key;
		}
	}
	else if (Key == EKeys::E)
	{
		Queue(TEXT("knock"), 1.);
	}
	else if (Key == EKeys::Q)
	{
		bSwitch = true;
	}
	else if (Key == EKeys::SpaceBar)
	{
		bJump = true;
	}
	return true;
}

FString FLiveInput::Sample(double Delta)
{
	if (Charging.IsValid())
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
	if (!Kick.Aim.IsZero())
	{
		Line += FString::Printf(TEXT(",\"aim_x\":%.0f,\"aim_y\":%.0f"), Kick.Aim.X, Kick.Aim.Y);
	}
	bJump = false;
	bSwitch = false;
	Tap = FVector2D::ZeroVector;
	return Line + TEXT("}");
}
