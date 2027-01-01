#include "Dom/JsonObject.h"
#include "Misc/AutomationTest.h"
#include "Play/LiveInput.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

#if WITH_DEV_AUTOMATION_TESTS

/** Every case of tools/check_live_input.gd, in the same order and with the same names. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FInputTest, "FootBall.Live.Input",
	EAutomationTestFlags::EditorContext | EAutomationTestFlags::ClientContext | EAutomationTestFlags::EngineFilter)
bool FInputTest::RunTest(const FString&)
{
	struct FCommand
	{
		double X, Z, Power, AimX, AimY;
		FString Action;
		bool bSprint, bJump, bSwitch, bAim;
		int32 Fields;
		bool Idle() const
		{
			return X == 0. && Z == 0. && Power == 0. && Action.IsEmpty() && !bSprint && !bJump && !bSwitch && !bAim && Fields == 7;
		}
	};
	FLiveInput Pad;
	const auto Press = [&Pad](const FKey& Key, bool bDown = true) { Pad.Key(Key, bDown); };
	const auto Hit = [&Pad](const FKey& Key) { Pad.Key(Key, true); Pad.Key(Key, false); };
	const auto Button = [&Pad](const FKey& Key, bool bDown = true, int32 Device = 0) { Pad.Key(Key, bDown, Device); };
	const auto Tap = [&Pad](const FKey& Key, int32 Device = 0) { Pad.Key(Key, true, Device); Pad.Key(Key, false, Device); };
	const auto X = [&Pad](double Value, int32 Device = 0) { Pad.Axis(EKeys::Gamepad_LeftX, Value, Device); };
	// Godot counts down as positive, the engine up.
	const auto Y = [&Pad](double Value, int32 Device = 0) { Pad.Axis(EKeys::Gamepad_LeftY, -Value, Device); };
	const auto LT = [&Pad](double Value) { Pad.Axis(EKeys::Gamepad_LeftTriggerAxis, Value, 0); };
	const auto RT = [&Pad](double Value) { Pad.Axis(EKeys::Gamepad_RightTriggerAxis, Value, 0); };
	const auto Next = [&](double Delta = 1. / 60.)
	{
		TSharedPtr<FJsonObject> Out;
		FCommand C{};
		if (!FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Pad.Sample(Delta)), Out))
		{
			AddError(TEXT("no JSON"));
			return C;
		}
		C.X = Out->GetNumberField(TEXT("x"));
		C.Z = Out->GetNumberField(TEXT("z"));
		C.Power = Out->GetNumberField(TEXT("power"));
		C.Action = Out->GetStringField(TEXT("action"));
		C.bSprint = Out->GetBoolField(TEXT("sprint"));
		C.bJump = Out->GetBoolField(TEXT("jump"));
		C.bSwitch = Out->GetBoolField(TEXT("switch"));
		C.bAim = Out->TryGetNumberField(TEXT("aim_x"), C.AimX) | Out->TryGetNumberField(TEXT("aim_y"), C.AimY);
		C.Fields = Out->Values.Num() - (C.bAim ? 2 : 0);
		return C;
	};
	const auto Idle = [&] { return Next().Idle(); };
	const auto Near = [](double A, double B) { return FMath::Abs(A - B) < 2e-5; };
	const auto Expect = [this](bool bOk, const TCHAR* Label) { TestTrue(Label, bOk); };

	Expect(Idle(), TEXT("initial state"));
	Press(EKeys::W);
	Press(EKeys::Right);
	Press(EKeys::LeftShift);
	FCommand P = Next();
	Expect(Near(P.X, FMath::Sqrt(0.5)) && Near(P.Z, -FMath::Sqrt(0.5)) && P.bSprint, TEXT("diagonal"));
	Press(EKeys::A);
	Press(EKeys::Down);
	P = Next();
	Expect(P.X == 0. && P.Z == 0., TEXT("opposite inputs"));
	Pad.Reset();
	Press(EKeys::Left);
	Press(EKeys::S);
	P = Next();
	Expect(P.X < 0. && P.Z > 0., TEXT("negative x, positive z"));
	Pad.Reset();
	Press(EKeys::SpaceBar);
	Press(EKeys::Q);
	P = Next();
	Expect(P.bJump && P.bSwitch, TEXT("jump and switch edges"));
	Press(EKeys::SpaceBar);
	Press(EKeys::Q);
	Expect(Idle(), TEXT("repeat suppression"));
	Press(EKeys::SpaceBar, false);
	Hit(EKeys::SpaceBar);
	Expect(Next().bJump && Idle(), TEXT("short tap between samples"));
	for (const FKey& Key : {EKeys::J, EKeys::K, EKeys::L, EKeys::I, EKeys::U, EKeys::E})
	{
		Hit(Key);
	}
	for (const TCHAR* Name : {TEXT("pass"), TEXT("shot"), TEXT("cross"), TEXT("long"), TEXT("through"), TEXT("knock")})
	{
		P = Next();
		Expect(P.Action == Name && P.Power > 0., Name);
	}
	Expect(Idle(), TEXT("queue drained"));
	Press(EKeys::K);
	Expect(Next(0.375).Action.IsEmpty() && Near(Pad.Charge(), 0.5), TEXT("charge held"));
	Press(EKeys::K, false);
	P = Next();
	Expect(P.Action == TEXT("shot") && Near(P.Power, 0.65) && Pad.Charge() == 0., TEXT("charge release"));
	Press(EKeys::U);
	Next(1.);
	Expect(Pad.Charge() == 1., TEXT("charge capped"));
	Press(EKeys::U, false);
	Expect(Next().Power == 1. && Idle(), TEXT("max strength"));
	Press(EKeys::Escape);
	Press(EKeys::BackSpace);
	Expect(Pad.TakePause() && !Pad.TakePause(), TEXT("pause"));
	Expect(Pad.TakeBack() && !Pad.TakeBack(), TEXT("back"));
	Press(EKeys::LeftShift);
	Press(EKeys::W);
	Press(EKeys::J);
	Next(0.2);
	Press(EKeys::E);
	Press(EKeys::SpaceBar);
	Pad.Reset(); // what the controller does when the window loses the keyboard
	Press(EKeys::J, false);
	Expect(Idle() && Pad.Charge() == 0., TEXT("focus clears movement, edges and charge"));

	X(0.10);
	Expect(Idle(), TEXT("drift ignored"));
	X(0.15);
	Y(-0.15);
	P = Next();
	Expect(P.X > 0. && Near(P.X, -P.Z), TEXT("radial diagonal crosses threshold"));
	Y(0.);
	X(0.59);
	Expect(Near(Next().X, 0.5), TEXT("stick midpoint preserved"));
	Y(-1.);
	P = Next();
	Expect(P.Z < 0. && Near(FVector2D(P.X, P.Z).Size(), 1.), TEXT("stick magnitude capped"));
	X(0.12);
	Y(0.10);
	Expect(Idle(), TEXT("radial dead zone"));
	Button(EKeys::Gamepad_DPad_Down);
	Expect(Next().Z == 1., TEXT("dpad"));
	Button(EKeys::Gamepad_DPad_Down, false);
	LT(0.70);
	RT(0.92);
	P = Next();
	Expect(P.bJump && P.bSprint, TEXT("trigger press"));
	LT(0.43);
	LT(0.65);
	RT(0.48);
	P = Next();
	Expect(!P.bJump && P.bSprint, TEXT("trigger hysteresis"));
	LT(0.20);
	RT(0.1);
	LT(0.72);
	Expect(Next().bJump && Idle(), TEXT("trigger rearmed"));
	Button(EKeys::Gamepad_RightShoulder);
	Expect(Next().bSprint, TEXT("sprint button"));
	Button(EKeys::Gamepad_RightShoulder, false);
	for (const FKey& Key : {EKeys::Gamepad_FaceButton_Bottom, EKeys::Gamepad_FaceButton_Right, EKeys::Gamepad_FaceButton_Left,
		EKeys::Gamepad_FaceButton_Top, EKeys::Gamepad_RightThumbstick})
	{
		Tap(Key);
	}
	for (const TCHAR* Name : {TEXT("pass"), TEXT("shot"), TEXT("cross"), TEXT("through"), TEXT("knock")})
	{
		Expect(Next().Action == Name, Name);
	}
	Button(EKeys::Gamepad_LeftShoulder);
	Button(EKeys::Gamepad_FaceButton_Left);
	Button(EKeys::Gamepad_LeftShoulder, false);
	Button(EKeys::Gamepad_FaceButton_Left, false);
	P = Next();
	Expect(P.Action == TEXT("long") && !P.bSwitch, TEXT("chord survives modifier release"));
	Tap(EKeys::Gamepad_LeftShoulder);
	Expect(Next().bSwitch && Idle(), TEXT("single shoulder tap"));
	Button(EKeys::Gamepad_Special_Right);
	Button(EKeys::Gamepad_Special_Left);
	Expect(Pad.TakePause() && Pad.TakeBack(), TEXT("joy menus"));
	Button(EKeys::Gamepad_FaceButton_Left);
	X(0.9);
	Y(0.08, 1);
	Next(0.25);
	Expect(Pad.Charge() > 0., TEXT("idle second pad ignored"));
	Button(EKeys::Gamepad_FaceButton_Bottom, true, 1);
	Button(EKeys::Gamepad_FaceButton_Left, false, 0);
	Button(EKeys::Gamepad_FaceButton_Bottom, false, 1);
	P = Next();
	Expect(P.X == 0. && P.Action == TEXT("pass") && Idle(), TEXT("pad switch cancels stale input"));
	Button(EKeys::Gamepad_DPad_Right, true, 1);
	Pad.Disconnect(1);
	Expect(Idle(), TEXT("unplug"));
	Button(EKeys::Gamepad_FaceButton_Right);
	Press(EKeys::D);
	Button(EKeys::Gamepad_FaceButton_Right, false);
	P = Next();
	Expect(P.X == 1. && P.Action.IsEmpty(), TEXT("keyboard takes over"));
	Pad.Reset();
	Press(EKeys::K);
	Next(0.2);
	Hit(EKeys::U);
	Expect(Next().Action.IsEmpty() && Pad.Charge() > 0., TEXT("overlap preserves the first kick"));
	Press(EKeys::K, false);
	Expect(Next().Action == TEXT("shot") && Idle(), TEXT("overlap cannot fire an extra kick"));
	Press(EKeys::D);
	Press(EKeys::Escape);
	Press(EKeys::BackSpace);
	Pad.Reset();
	Expect(Idle() && !Pad.TakePause() && !Pad.TakeBack(), TEXT("reset clears menus"));
	Button(EKeys::Gamepad_LeftShoulder);
	Tap(EKeys::Gamepad_FaceButton_Left);
	Button(EKeys::Gamepad_LeftShoulder, false);
	P = Next();
	Expect(P.Action == TEXT("long") && !P.bSwitch, TEXT("chord released in the other order"));
	Press(EKeys::K);
	Next(-0.25);
	Next(NAN);
	Expect(Pad.Charge() == 0., TEXT("invalid time does not poison power"));

	// Aim
	Pad.Reset();
	Press(EKeys::D);
	Press(EKeys::Z);
	Press(EKeys::X);
	Press(EKeys::K);
	Expect(!Next().bAim, TEXT("no target before release"));
	Press(EKeys::K, false);
	Press(EKeys::Z, false);
	Press(EKeys::C);
	P = Next();
	Expect(P.X == 1. && P.AimX == -1. && P.AimY == -1., TEXT("target latched apart from the run"));
	Expect(!Next().bAim, TEXT("target sent once"));
	Hit(EKeys::J);
	Expect(!Next().bAim, TEXT("passes have no goal target"));
	Pad.Reset();
	Hit(EKeys::K);
	Expect(!Next().bAim, TEXT("neutral target omitted"));
	Button(EKeys::Gamepad_FaceButton_Right);
	Pad.Axis(EKeys::Gamepad_RightX, 0.6, 0);
	Pad.Axis(EKeys::Gamepad_RightY, 0.8, 0);
	Pad.Axis(EKeys::Gamepad_RightX, -1., 1);
	Button(EKeys::Gamepad_FaceButton_Right, false);
	P = Next();
	Expect(P.Action == TEXT("shot") && Near(P.AimX, 0.6) && Near(P.AimY, 0.8), TEXT("right stick aims"));
	Pad.Axis(EKeys::Gamepad_RightX, 0.2, 0);
	Pad.Axis(EKeys::Gamepad_RightY, -0.2, 0);
	Tap(EKeys::Gamepad_FaceButton_Right);
	Expect(!Next().bAim && Idle(), TEXT("right stick drift ignored"));

	// Walk
	Pad.Reset();
	X(0.175);
	Expect(Idle(), TEXT("resting stick stays idle"));
	X(0.181);
	const double Slow = Next().X;
	Expect(Slow > 0.12 && Slow < 0.13, TEXT("walk clears host dead zone"));
	X(0.175);
	Expect(Near(Next().X, FLiveInput::WalkMin), TEXT("walk survives jitter"));
	X(0.159);
	X(0.179);
	Expect(Idle(), TEXT("noise after release cannot restart motion"));
	double Last = 0, Fine = 0, Fast = 0;
	bool bRising = true;
	for (int32 I = 19; I <= 100; ++I)
	{
		X(I / 100.);
		const double Now = Next().X;
		bRising &= Now > Last && Now <= 1.;
		(I == 20 ? Fine : Fast) = Now - Last;
		Last = Now;
	}
	Expect(bRising && Last == 1., TEXT("continuous increasing speed to full tilt"));
	Expect(Fine > 0. && Fine < Fast, TEXT("smaller low-speed increments"));
	X(-1.);
	Expect(Next().X == -1., TEXT("stick reversal has no frame lag"));
	X(-0.17, 1);
	Expect(Next().X == -1., TEXT("resting second pad does not inherit active threshold"));

	// Edges
	Pad.Reset();
	Hit(EKeys::A);
	Expect(Next().X == -1. && Idle(), TEXT("sub-frame movement tap once"));
	Tap(EKeys::Gamepad_DPad_Up);
	Expect(Next().Z == -1. && Idle(), TEXT("sub-frame dpad tap once"));
	Press(EKeys::A);
	Expect(Next().X == -1., TEXT("move left"));
	Press(EKeys::A, false);
	Press(EKeys::D);
	Expect(Next().X == 1., TEXT("keyboard reversal instant"));
	Press(EKeys::D, false);
	Press(EKeys::K);
	Next(0.375);
	Press(EKeys::W);
	Press(EKeys::LeftShift);
	Press(EKeys::K, false);
	Press(EKeys::LeftShift, false);
	Press(EKeys::W, false);
	Press(EKeys::S);
	P = Next();
	Expect(P.Action == TEXT("shot") && Near(P.Power, 0.65) && P.bSprint && P.Z == -1., TEXT("release latches direction and sprint after charge"));
	Expect(P.Fields == 7, TEXT("no internal fields sent to CLI"));
	P = Next();
	Expect(P.Z == 1. && !P.bSprint && P.Action.IsEmpty(), TEXT("movement restored on next tick"));
	Press(EKeys::S, false);
	Hit(EKeys::J);
	Press(EKeys::A);
	Hit(EKeys::E);
	Press(EKeys::A, false);
	Press(EKeys::D);
	Hit(EKeys::U);
	Press(EKeys::D, false);
	P = Next();
	Expect(P.Action == TEXT("pass") && P.X == 0. && P.Z == 0., TEXT("neutral tap retains automatic aim"));
	P = Next();
	Expect(P.Action == TEXT("knock") && P.X == -1., TEXT("knock snapshots direction on press"));
	P = Next();
	Expect(P.Action == TEXT("through") && P.X == 1. && Idle(), TEXT("queued taps keep individual aims"));
	X(-0.59);
	Tap(EKeys::Gamepad_FaceButton_Left);
	X(0.80);
	P = Next();
	Expect(P.Action == TEXT("cross") && Near(P.X, -0.5) && Next().X > 0.5, TEXT("stick release keeps magnitude and heading"));

	// Interruptions
	Pad.Reset();
	Press(EKeys::W);
	Hit(EKeys::J);
	Press(EKeys::Escape);
	Expect(Pad.TakePause(), TEXT("pause during queued action"));
	Pad.Reset();
	Expect(Idle(), TEXT("resume does not play pre-pause kick"));
	Button(EKeys::Gamepad_FaceButton_Right);
	X(0.77);
	Next(0.3);
	Button(EKeys::Gamepad_FaceButton_Right, false);
	Button(EKeys::Gamepad_LeftShoulder);
	Pad.Disconnect(0);
	Button(EKeys::Gamepad_LeftShoulder, false);
	Expect(Idle() && Pad.Charge() == 0., TEXT("unplug discards queued shot and shoulder chord"));
	X(0.17);
	Expect(Idle(), TEXT("fresh pad starts below activation threshold"));
	Hit(EKeys::D);
	Pad.Reset();
	Expect(Idle(), TEXT("focus loss clears direction tap"));

	// Only here: P pauses too, and keys of the menus are left to others.
	Press(EKeys::P);
	Expect(Pad.TakePause(), TEXT("P pauses"));
	Expect(!Pad.Key(EKeys::R, true) && !Pad.Key(EKeys::F3, true) && !Pad.Key(EKeys::Gamepad_LeftTrigger, true, 0), TEXT("other keys are not taken"));
	return true;
}

#endif
