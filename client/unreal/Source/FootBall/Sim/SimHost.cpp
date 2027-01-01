#include "Sim/SimHost.h"

#include "HAL/Event.h"
#include "HAL/PlatformTime.h"
#include "HAL/RunnableThread.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"
#include "Play/LiveSetup.h"

namespace
{
	constexpr int32 MaxReply = 262144;
	constexpr double Patience = 10.;
	constexpr double Farewell = 0.5;
}

FString FSimHost::DefaultProgram()
{
	FString Program;
	if (!FParse::Value(FCommandLine::Get(), TEXT("FootBallCli="), Program))
	{
#if PLATFORM_WINDOWS
		Program = FLiveSetup::BesideProgram(TEXT("football-cli.exe"), TEXT("target/release/football-cli.exe"));
#else
		Program = FLiveSetup::BesideProgram(TEXT("football-cli"), TEXT("target/release/football-cli"));
#endif
	}
	return FPaths::ConvertRelativePathToFull(Program);
}

bool FSimHost::Start(const FString& Program, const FString& Arguments)
{
	Close();
	Commands.Empty();
	Replies.Empty();
	EndReason.Reset();
	bEnded = false;
	bStopping = false;

	void* ChildInput = nullptr;
	void* ChildOutput = nullptr;
	void* ChildErrors = nullptr;
	const bool bPipes = FPlatformProcess::CreatePipe(ChildInput, Input, true)
		&& FPlatformProcess::CreatePipe(Output, ChildOutput)
		&& FPlatformProcess::CreatePipe(Errors, ChildErrors);
	if (bPipes)
	{
		Process = FPlatformProcess::CreateProc(*Program, *Arguments, false, true, true, &Id, 0, nullptr,
			ChildOutput, ChildInput, ChildErrors);
	}
	// Keeping the child's ends open here would hide its exit from us.
	FPlatformProcess::ClosePipe(ChildInput, ChildOutput);
	FPlatformProcess::ClosePipe(nullptr, ChildErrors);
	if (!Process.IsValid())
	{
		FPlatformProcess::ClosePipe(Output, Input);
		FPlatformProcess::ClosePipe(Errors, nullptr);
		Input = Output = Errors = nullptr;
		EndReason = TEXT("無法啟動模擬器：") + Program;
		bEnded = true;
		return false;
	}
	Wake = FPlatformProcess::GetSynchEventFromPool();
	Answered = FPlatformProcess::GetSynchEventFromPool();
	Thread = FRunnableThread::Create(this, TEXT("FootBallSimHost"));
	return true;
}

void FSimHost::Close()
{
	if (!Thread)
	{
		return;
	}
	bStopping = true;
	Wake->Trigger();
	Thread->WaitForCompletion();
	delete Thread;
	Thread = nullptr;
	FPlatformProcess::ReturnSynchEventToPool(Wake);
	FPlatformProcess::ReturnSynchEventToPool(Answered);
	Wake = Answered = nullptr;
}

void FSimHost::Send(const FString& Line)
{
	Commands.Enqueue(Line);
	if (Wake)
	{
		Wake->Trigger();
	}
}

bool FSimHost::Receive(TArray<uint8>& Line)
{
	return Replies.Dequeue(Line);
}

bool FSimHost::Receive(TArray<uint8>& Line, double Seconds)
{
	const double End = FPlatformTime::Seconds() + Seconds;
	while (!Receive(Line))
	{
		const double Left = End - FPlatformTime::Seconds();
		if (Left <= 0. || bEnded || !Answered)
		{
			return Receive(Line);
		}
		Answered->Wait(FTimespan::FromSeconds(Left));
	}
	return true;
}

bool FSimHost::Read(TArray<uint8>& Pending)
{
	TArray<uint8> Part;
	if (!FPlatformProcess::ReadPipeToArray(Output, Part) || Part.IsEmpty())
	{
		return false;
	}
	// A reply spans several pipe buffers. Only the new part can hold its end.
	int32 From = Pending.Num();
	Pending.Append(Part);
	for (int32 I = From; I < Pending.Num(); ++I)
	{
		if (Pending[I] == '\n')
		{
			Replies.Enqueue(TArray<uint8>(Pending.GetData(), I + 1));
			Pending.RemoveAt(0, I + 1);
			I = -1;
			Answered->Trigger();
		}
	}
	return true;
}

void FSimHost::Exchange()
{
	TArray<uint8> Pending;
	TArray<uint8> Complaint;
	// The simulator speaks first.
	bool bWaiting = true;
	double Since = FPlatformTime::Seconds();
	while (!bStopping)
	{
		FString Command;
		if (Commands.Dequeue(Command))
		{
			const FTCHARToUTF8 Text(*(Command + TEXT("\n")));
			FPlatformProcess::WritePipe(Input, reinterpret_cast<const uint8*>(Text.Get()), Text.Length());
			bWaiting = true;
			Since = FPlatformTime::Seconds();
		}
		// Ask before reading, so that nothing written before the exit is lost.
		const bool bAlive = FPlatformProcess::IsProcRunning(Process);
		TArray<uint8> Part;
		if (FPlatformProcess::ReadPipeToArray(Errors, Part) && Complaint.Num() < 4096)
		{
			Complaint.Append(Part);
		}
		if (Read(Pending))
		{
			bWaiting = !Pending.IsEmpty();
			if (Pending.Num() > MaxReply)
			{
				EndReason = TEXT("比賽資料超過大小限制");
				return;
			}
			continue;
		}
		const double Waited = FPlatformTime::Seconds() - Since;
		if (!bAlive)
		{
			const FUTF8ToTCHAR Text(reinterpret_cast<const ANSICHAR*>(Complaint.GetData()), Complaint.Num());
			EndReason = FString::ConstructFromPtrSize(Text.Get(), Text.Length()).TrimStartAndEnd();
			if (EndReason.IsEmpty())
			{
				EndReason = TEXT("模擬器已結束");
			}
			return;
		}
		if (bWaiting && Waited > Patience)
		{
			EndReason = TEXT("模擬器未回應，請重新開始");
			return;
		}
		if (!bWaiting)
		{
			Wake->Wait(20);
		}
		else
		{
			// Replies usually take a fraction of a millisecond.
			FPlatformProcess::SleepNoStats(Waited < 0.003 ? 0.f : 0.001f);
		}
	}
}

uint32 FSimHost::Run()
{
	Exchange();
	FPlatformProcess::ClosePipe(nullptr, Input);
	Input = nullptr;
	const double End = FPlatformTime::Seconds() + Farewell;
	TArray<uint8> Rest;
	while (FPlatformProcess::IsProcRunning(Process) && FPlatformTime::Seconds() < End)
	{
		// It may still be writing, and a full pipe would keep it from ending.
		FPlatformProcess::ReadPipeToArray(Output, Rest);
		FPlatformProcess::ReadPipeToArray(Errors, Rest);
		FPlatformProcess::SleepNoStats(0.001f);
	}
	if (FPlatformProcess::IsProcRunning(Process))
	{
		FPlatformProcess::TerminateProc(Process);
	}
	FPlatformProcess::CloseProc(Process);
	FPlatformProcess::ClosePipe(Output, nullptr);
	FPlatformProcess::ClosePipe(Errors, nullptr);
	Output = Errors = nullptr;
	bEnded = true;
	Answered->Trigger();
	return 0;
}
