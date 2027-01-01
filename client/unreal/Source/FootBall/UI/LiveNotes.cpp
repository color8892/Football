#include "UI/LiveNotes.h"

#include "Play/LiveCamera.h"
#include "Sim/SimState.h"

namespace
{
	const TCHAR* Trouble(const FString& Reason)
	{
		static const TMap<FString, const TCHAR*> Words = {
			{TEXT("the model file is missing"), TEXT("找不到模型檔")},
			{TEXT("the model file is damaged"), TEXT("模型檔損壞")},
			{TEXT("not a model file"), TEXT("不是模型檔")},
			{TEXT("too many late or broken answers"), TEXT("模型反應太慢或輸出異常")},
			{TEXT("needs 11 players a side and --composure"), TEXT("目前的比賽設定不支援")}};
		const TCHAR* const* Found = Words.Find(Reason);
		return Found ? *Found : TEXT("模型檔版本不符");
	}

	/** A choice from a newer model must not read past the list. */
	template <int32 N>
	const TCHAR* Pick(const TCHAR* const (&Words)[N], int32 Index)
	{
		return Index >= 0 && Index < N ? Words[Index] : TEXT("？");
	}

	const TCHAR* const Delays[] = {TEXT("立刻"), TEXT("0.35 秒後"), TEXT("0.7 秒後")};
	const TCHAR* const Flights[] = {TEXT("低平快球"), TEXT("半高球"), TEXT("內弧"), TEXT("外弧"), TEXT("高吊"), TEXT("倒三角")};
	const TCHAR* const Areas[] = {TEXT("近柱"), TEXT("中路"), TEXT("遠柱")};
	const TCHAR* const Times[] = {TEXT("提早"), TEXT("照常"), TEXT("延後")};
	const TCHAR* const Goals[] = {TEXT("照常處理"), TEXT("近柱低"), TEXT("近柱高"), TEXT("遠柱低"), TEXT("遠柱高"), TEXT("頂給隊友")};
	const TCHAR* const Leads[] = {TEXT("照內建打法"), TEXT("向前慢帶"), TEXT("向前衝刺"), TEXT("左前慢帶"), TEXT("左前衝刺"),
		TEXT("右前慢帶"), TEXT("右前衝刺"), TEXT("向左慢帶"), TEXT("向左衝刺"), TEXT("向右慢帶"), TEXT("向右衝刺"),
		TEXT("回頭慢帶"), TEXT("回頭衝刺")};
}

FString FootBallNotes::Who(int32 Player, int32 TeamSize)
{
	return FString::Printf(TEXT("%s %d 號"), Player < TeamSize ? TEXT("藍") : TEXT("紅"), 1 + Player % TeamSize);
}

FString FootBallNotes::News(const FSimEvent& Event)
{
	static const TMap<FString, const TCHAR*> Words = {
		{TEXT("kickoff"), TEXT("開球")}, {TEXT("halftime"), TEXT("下半場")}, {TEXT("offside"), TEXT("越位")},
		{TEXT("corner"), TEXT("角球")}, {TEXT("free_kick"), TEXT("自由球")}, {TEXT("penalty"), TEXT("十二碼")},
		{TEXT("yellow"), TEXT("黃牌")}, {TEXT("red"), TEXT("紅牌")}, {TEXT("header"), TEXT("頭球")},
		{TEXT("punch"), TEXT("擊球解圍")}, {TEXT("parry"), TEXT("撲擋")}, {TEXT("catch"), TEXT("接穩")},
		{TEXT("cross"), TEXT("傳中")}, {TEXT("injury"), TEXT("受傷")}, {TEXT("goal"), TEXT("進球")}};
	const TCHAR* const* Found = Words.Find(Event.Kind);
	if (!Found)
	{
		return FString();
	}
	FString Title = *Found;
	if (Event.Kind == TEXT("goal") && Event.Points == 2)
	{
		Title = TEXT("頭球進球 +2");
	}
	const bool bSide = Event.Kind != TEXT("halftime") && (Event.Team == 0 || Event.Team == 1);
	return bSide ? FString(Event.Team ? TEXT("紅隊　") : TEXT("藍隊　")) + Title : Title;
}

FString FootBallNotes::Possession(const FSimState& State)
{
	return State.Owner < 0 ? TEXT("無人持球")
		: State.Owner == State.Selected ? TEXT("持球中")
		: State.Owner < State.TeamSize ? TEXT("隊友持球")
		: TEXT("對手持球");
}

FString FootBallNotes::Result(const FSimState& State)
{
	return State.Score[0] == State.Score[1] ? TEXT("平手") : State.Score[0] > State.Score[1] ? TEXT("藍隊勝利") : TEXT("紅隊勝利");
}

FString FootBallNotes::Clock(const FSimState& State)
{
	const int32 Seconds = State.Tick / 120;
	return FString::Printf(TEXT("%d:%02d"), Seconds / 60, Seconds % 60);
}

TArray<FString> FootBallNotes::Pair(const FSimState& State, const FString& LastHeader)
{
	const FSimAdvice& Pair = State.Pair;
	if (!Pair.bPresent)
	{
		return {};
	}
	if (!Pair.bOn)
	{
		return {TEXT("AI 傳中已停用，改用內建打法"), Trouble(Pair.Reason)};
	}
	FString Said = TEXT("還沒有決策");
	if (Pair.Player >= 0)
	{
		const int32 K = Pair.Choice;
		Said = Who(Pair.Player, State.TeamSize) + TEXT("　") + (Pair.Kind == TEXT("serve")
			? FString(Pick(Delays, K / 36)) + Pick(Flights, K / 6 % 6) + TEXT("傳") + Pick(Areas, K / 2 % 3)
			: FString(Pick(Times, K / 6)) + TEXT("搶點，") + Pick(Goals, K % 6));
	}
	FString Runner = TEXT("無人執行");
	if (Pair.Runner >= 0)
	{
		Runner = Who(Pair.Runner, State.TeamSize) + (Pair.bAirborne ? TEXT(" 已起跳") : TEXT(" 執行中"));
	}
	if (Pair.Landing)
	{
		Runner += FString::Printf(TEXT("　落點 %.1f 秒後"), Pair.Landing->Z);
	}
	return {TEXT("AI 傳中　F3 隱藏"), Said, Runner, TEXT("最近頭球　") + (LastHeader.IsEmpty() ? TEXT("無") : LastHeader)};
}

FString FootBallNotes::Dribble(const FSimState& State)
{
	const FSimAdvice& Lead = State.Dribble;
	if (!Lead.bPresent)
	{
		return FString();
	}
	if (!Lead.bOn)
	{
		return FString(TEXT("AI 盤帶已停用：")) + Trouble(Lead.Reason);
	}
	return Lead.Player < 0 ? FString(TEXT("AI 盤帶　還沒有決策"))
		: TEXT("AI 盤帶　") + Who(Lead.Player, State.TeamSize) + TEXT("　") + Pick(Leads, Lead.Choice);
}

FootBallNotes::FGuide FootBallNotes::Guide(const FSimState& State, const FLiveCamera& Camera)
{
	FGuide Out;
	if (!State.Players.IsValidIndex(State.Selected))
	{
		return Out;
	}
	const FVector Body = State.Players[State.Selected].Points[2];
	const FVector2D At = Camera.Project(Body);
	Out.Number = State.Selected + 1;
	if (FMath::Abs(At.X) > 0.94 || FMath::Abs(At.Y) > 0.84)
	{
		// Leave room for the scoreboard, the hints and the charge bar.
		Out.bPin = true;
		Out.Pin = At / FMath::Max(FMath::Abs(At.X) / 0.92, FMath::Abs(At.Y) / 0.58);
	}
	if (State.Owner == State.Selected && FMath::Abs(State.Ball.X) > State.HalfWidth * 0.45
		&& State.Ball.Z * State.AttackZ > State.HalfLength * 0.28)
	{
		Out.Tip = FGuide::ETip::Cross;
	}
	else if (State.Owner < 0 && State.Ball.Y > 1. && FVector2D(Body.X - State.Ball.X, Body.Z - State.Ball.Z).Size() < 12.)
	{
		Out.Tip = FGuide::ETip::Header;
	}
	return Out;
}

FString FootBallNotes::Hint(FGuide::ETip Tip, bool bPad)
{
	switch (Tip)
	{
	case FGuide::ETip::Cross:
		return bPad ? TEXT("瞄準禁區　按住 X 蓄力，放開傳中") : TEXT("瞄準禁區　按住 L 蓄力，放開傳中");
	case FGuide::ETip::Header:
		return bPad ? TEXT("LT 起跳　B 頭球攻門　A 擺渡") : TEXT("空白鍵 起跳　K 頭球攻門　J 擺渡");
	default:
		return bPad ? TEXT("A 傳球　B 射門　X 傳中　LT 起跳　LB 切人") : TEXT("J 傳球　K 射門　L 傳中　空白鍵 起跳　Q 切人");
	}
}

void FootBallNotes::FDrill::Reset()
{
	*this = FDrill();
}

void FootBallNotes::FDrill::Read(const FSimState& State)
{
	static const TMap<FString, const TCHAR*> Words = {
		{TEXT("cross"), TEXT("傳中")}, {TEXT("header"), TEXT("頭球")}, {TEXT("shot"), TEXT("射門")}, {TEXT("block"), TEXT("擋球")},
		{TEXT("chest"), TEXT("胸停")}, {TEXT("thigh"), TEXT("腿停")}, {TEXT("catch"), TEXT("摘球")}, {TEXT("parry"), TEXT("撲擋")},
		{TEXT("punch"), TEXT("擊出")}, {TEXT("trap"), TEXT("停球")}, {TEXT("long"), TEXT("長傳")}, {TEXT("pass"), TEXT("傳球")}};
	if (!Last.IsEmpty() && State.Tick - Last.Last().Tick > 480)
	{
		Last.Reset();
	}
	for (const FSimContact& Contact : State.Contacts)
	{
		const TCHAR* const* Word = Words.Find(Contact.Action);
		if (!Word)
		{
			continue;
		}
		if (Contact.Action == TEXT("cross"))
		{
			Last.Reset();
		}
		const bool bBlue = Contact.Player < State.TeamSize;
		Last.Add({bBlue, FString::Printf(TEXT("%s %d　%s"), bBlue ? TEXT("藍") : TEXT("紅"), 1 + Contact.Player % State.TeamSize, *Word),
			FString::Printf(TEXT("%d → %d km/h"), FMath::RoundToInt32(Contact.Before * 3.6), FMath::RoundToInt32(Contact.After * 3.6)), Contact.Tick});
		if (Last.Num() > 3)
		{
			Last.RemoveAt(0);
		}
	}
	// The sides may show up one after the other. The first reaction of each counts.
	for (const FSimPursuit& Pursuit : State.Pursuits)
	{
		const int32 Origin = Pursuit.Tick - Pursuit.Reaction;
		if (Origin != Loose)
		{
			Loose = Origin;
			Runners[0].Reset();
			Runners[1].Reset();
		}
		for (int32 Team = 0; Team < 2; ++Team)
		{
			if (Pursuit.Runners[Team] >= 0 && Runners[Team].IsEmpty())
			{
				Runners[Team] = Who(Pursuit.Runners[Team], State.TeamSize)
					+ FString::Printf(TEXT(" %d ms"), FMath::RoundToInt32(Pursuit.Reaction * 1000. / 120.));
			}
		}
	}
}

FString FootBallNotes::FDrill::Line(bool bLeft, int32 Tick) const
{
	if (Loose >= 0 && Tick - Loose < 300)
	{
		return TEXT("二點球反應　") + Runners[0] + TEXT("　") + Runners[1] + TEXT("　R 重試");
	}
	return FString(bLeft ? TEXT("左路") : TEXT("右路")) + TEXT("　斜前近柱　橫向蓄力遠柱　後拉倒三角　R 重試　Tab 換邊");
}
