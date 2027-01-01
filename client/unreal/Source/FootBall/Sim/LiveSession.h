#pragma once

#include "CoreMinimal.h"
#include "Sim/SimHost.h"
#include "Sim/SimState.h"

/** One live match: paces the simulator at 30 commands a second and checks its replies. */
class FLiveSession
{
public:
	static constexpr double Step = 1. / 30.;
	static constexpr int32 TicksPerStep = 4;

	bool Start(const FString& Arguments);
	void Stop();
	/**
	 * Call once per picture. Command gives the next line and is called once per step. An empty line keeps the clock
	 * where it is.
	 * Presented is called for every new state. Returns false once the match has failed.
	 */
	bool Advance(double Delta, TFunctionRef<FString()> Command, TFunctionRef<void(const FSimState&)> Presented);

	const FSimState& State() const { return Current; }
	bool HasState() const { return bStarted; }
	/** How far the clock has moved from the newest state to the one after it, 0 to 1. */
	double Progress() const { return FMath::Clamp(Elapsed / Step, 0., 1.); }
	bool IsDone() const { return bStarted && Current.bDone; }
	const FString& Error() const { return Failure; }
	const FSimHost& Process() const { return Host; }

private:
	bool Fail(const FString& Reason);
	bool Accept(const TArray<uint8>& Line, TFunctionRef<void(const FSimState&)> Presented);

	FSimHost Host;
	FSimState Current;
	FString Failure;
	double Elapsed = 0;
	bool bStarted = false;
	bool bPending = false;
};
