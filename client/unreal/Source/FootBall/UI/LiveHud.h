#pragma once

#include "CoreMinimal.h"
#include "Play/LiveSetup.h"
#include "UI/LiveNotes.h"
#include "Widgets/SCompoundWidget.h"

struct FSimState;
class SBox;
class SConstraintCanvas;
class SEdgePin;
class STextBlock;

/** Everything on top of the picture: score, player, hints, news, F3 and the menus. */
class SLiveHud : public SCompoundWidget
{
public:
	enum class EScreen : uint8 { None, Loading, Paused, Finished, Failed };

	SLATE_BEGIN_ARGS(SLiveHud) {}
		SLATE_EVENT(FSimpleDelegate, OnPause)
		SLATE_EVENT(FSimpleDelegate, OnResume)
		SLATE_EVENT(FSimpleDelegate, OnRestart)
		SLATE_EVENT(FSimpleDelegate, OnLeave)
	SLATE_END_ARGS()

	void Construct(const FArguments& Args);
	void Show(const FSimState& State, const FootBallNotes::FGuide& Guide, double Charge, bool bPad);
	/** News fade with the clock of the screen, and wait while a menu is open. */
	void Advance(double Delta);
	/** Reason is shown when the match failed. */
	void Open(EScreen Screen, const FString& Reason = FString());
	EScreen Screen() const { return Current; }
	/** Tips and the last touches for crosses from one side. Nothing in a match. */
	void Practice(ELiveWing InWing);
	/** Said on the last page: where the match was kept. */
	void Kept(const FString& InFile) { File = InFile; }
	bool TogglePlan();

	/** The buttons of the open menu, for keys and gamepads. */
	bool HasButtons() const { return !Buttons.IsEmpty(); }
	void Move(int32 By);
	void Press();

private:
	struct FButton
	{
		FString Text;
		FSimpleDelegate Act;
	};

	void Announce(const FSimState& State);
	TSharedRef<SWidget> Card(const FString& Reason);

	FSimpleDelegate Pause, Resume, Restart, Leave;
	TSharedPtr<SConstraintCanvas> Strip;
	TSharedPtr<SBox> Modal;
	TSharedPtr<STextBlock> Clock, Score, Selected, Possession, Attack, Hint, Headline, Lead;
	TSharedPtr<STextBlock> Plan[4];
	TSharedPtr<SWidget> PlanPanel, LeadPanel, Notice, ChargePanel, DrillPanel, TouchPanel;
	TSharedPtr<STextBlock> DrillLine, Touch[3], Speed[3];
	FootBallNotes::FDrill Drill;
	ELiveWing Wing = ELiveWing::None;
	TSharedPtr<SBox> Progress, Stamina, ChargeFill;
	TSharedPtr<SEdgePin> Pin;
	TArray<FButton> Buttons;
	int32 Chosen = 0;
	EScreen Current = EScreen::None;
	FLinearColor StaminaColor = FLinearColor::White;
	FString Time, Scoreline, Outcome, LastHeader, File;
	int32 LastTick = INDEX_NONE;
	double NoticeTime = 0;
	bool bGoal = false;
	bool bPlan = false;
};
