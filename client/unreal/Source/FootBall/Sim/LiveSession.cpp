#include "Sim/LiveSession.h"

bool FLiveSession::Start(const FString& Arguments)
{
	Current = FSimState();
	Failure.Reset();
	Elapsed = 0;
	bStarted = false;
	bPending = true;
	return Host.Start(FSimHost::DefaultProgram(), Arguments) || Fail(Host.Reason());
}

void FLiveSession::Stop()
{
	Host.Close();
}

bool FLiveSession::Fail(const FString& Reason)
{
	Failure = Reason;
	Host.Close();
	return false;
}

bool FLiveSession::Accept(const TArray<uint8>& Line, TFunctionRef<void(const FSimState&)> Presented)
{
	FSimState Next;
	FString Reason;
	if (!FSimState::Parse(Line, Next, Reason))
	{
		return Fail(Reason);
	}
	if (Next.Tick != (bStarted ? Current.Tick + TicksPerStep : 0)
		|| (bStarted && Next.Players.Num() != Current.Players.Num()))
	{
		return Fail(TEXT("比賽時間不連續"));
	}
	Current = MoveTemp(Next);
	bStarted = true;
	bPending = false;
	Presented(Current);
	return true;
}

bool FLiveSession::Advance(double Delta, TFunctionRef<FString()> Command, TFunctionRef<void(const FSimState&)> Presented)
{
	if (!Failure.IsEmpty())
	{
		return false;
	}
	if (IsDone())
	{
		return true;
	}
	if (bStarted)
	{
		// After a hitch the match goes on from where it was instead of racing to catch up.
		Elapsed = FMath::Min(Elapsed + Delta, Step * 3.);
	}
	TArray<uint8> Line;
	// Enough for the usual reply, so that it is shown in the same picture.
	constexpr double Grace = 0.0015;
	for (;;)
	{
		if (bPending)
		{
			if (!Host.Receive(Line, bStarted ? Grace : 0.))
			{
				return !Host.HasEnded() || Fail(Host.Reason());
			}
			if (!Accept(Line, Presented))
			{
				return false;
			}
		}
		if (Current.bDone || Elapsed < Step)
		{
			return true;
		}
		const FString Order = Command();
		if (Order.IsEmpty())
		{
			Elapsed = Step;
			return true;
		}
		Elapsed -= Step;
		Host.Send(Order);
		bPending = true;
	}
}
