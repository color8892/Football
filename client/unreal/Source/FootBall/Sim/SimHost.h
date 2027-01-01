#pragma once

#include "Containers/Queue.h"
#include "CoreMinimal.h"
#include "HAL/PlatformProcess.h"
#include "HAL/Runnable.h"

#include <atomic>

/**
 * Runs football-cli --live and exchanges lines with it on a thread of its own,
 * so a slow or dead simulator never holds up the game thread.
 */
class FSimHost final : public FRunnable
{
public:
	virtual ~FSimHost() override { Close(); }

	bool Start(const FString& Program, const FString& Arguments);
	/** Closes its input, which ends the simulator; kills it if that does not help. */
	void Close();

	void Send(const FString& Line);
	/** The next reply, if there is one. */
	bool Receive(TArray<uint8>& Line);
	/** The same, but gives the simulator up to Seconds to answer. */
	bool Receive(TArray<uint8>& Line, double Seconds);

	/** The simulator has gone or stopped answering, and every reply has been read. */
	bool HasEnded() const { return bEnded && Replies.IsEmpty(); }
	/** Why it ended. Read after HasEnded. */
	const FString& Reason() const { return EndReason; }
	uint32 ProcessId() const { return Id; }
	/** Where cargo builds it in this repository, or beside a packaged game. -FootBallCli= names another. */
	static FString DefaultProgram();

private:
	virtual uint32 Run() override;
	/** Called by the engine, also while the thread object is deleted. */
	virtual void Stop() override { bStopping = true; }
	void Exchange();
	bool Read(TArray<uint8>& Pending);

	FProcHandle Process;
	FRunnableThread* Thread = nullptr;
	FEvent* Wake = nullptr;
	FEvent* Answered = nullptr;
	void* Input = nullptr;
	void* Output = nullptr;
	void* Errors = nullptr;
	uint32 Id = 0;
	TQueue<FString, EQueueMode::Spsc> Commands;
	TQueue<TArray<uint8>, EQueueMode::Spsc> Replies;
	std::atomic<bool> bStopping = false;
	std::atomic<bool> bEnded = false;
	FString EndReason;
};
