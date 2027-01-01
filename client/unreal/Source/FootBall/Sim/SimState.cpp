#include "Sim/SimState.h"

#include "Dom/JsonObject.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

namespace
{
	using FValues = TArray<TSharedPtr<FJsonValue>>;

	bool Numbers(const FValues& Values, double* Out, int32 Count)
	{
		if (Values.Num() != Count)
		{
			return false;
		}
		for (int32 I = 0; I < Count; ++I)
		{
			if (!Values[I].IsValid() || !Values[I]->TryGetNumber(Out[I]) || !FMath::IsFinite(Out[I]))
			{
				return false;
			}
		}
		return true;
	}

	bool Vector(const FValues& Values, FVector& Out)
	{
		return Numbers(Values, &Out.X, 3);
	}

	bool VectorField(const FJsonObject& Object, const TCHAR* Name, FVector& Out)
	{
		const FValues* Values;
		return Object.TryGetArrayField(Name, Values) && Vector(*Values, Out);
	}

	bool Points(const FJsonObject& Object, FVector* Out, int32 Count)
	{
		const FValues* Values;
		if (!Object.TryGetArrayField(TEXT("points"), Values) || Values->Num() != Count)
		{
			return false;
		}
		for (int32 I = 0; I < Count; ++I)
		{
			const FValues* Point;
			if (!(*Values)[I]->TryGetArray(Point) || !Vector(*Point, Out[I]))
			{
				return false;
			}
		}
		return true;
	}

	bool Advice(const FJsonObject& Root, const TCHAR* Name, FSimAdvice& Out)
	{
		const TSharedPtr<FJsonObject>* Item;
		if (!Root.HasTypedField<EJson::Object>(Name))
		{
			return true;
		}
		Root.TryGetObjectField(Name, Item);
		Out.bPresent = true;
		if (!(*Item)->TryGetBoolField(TEXT("on"), Out.bOn))
		{
			return false;
		}
		(*Item)->TryGetStringField(TEXT("reason"), Out.Reason);
		(*Item)->TryGetNumberField(TEXT("runner"), Out.Runner);
		(*Item)->TryGetBoolField(TEXT("airborne"), Out.bAirborne);
		const TSharedPtr<FJsonObject>* Last;
		if ((*Item)->TryGetObjectField(TEXT("last"), Last))
		{
			if (!(*Last)->TryGetNumberField(TEXT("player"), Out.Player)
				|| !(*Last)->TryGetNumberField(TEXT("choice"), Out.Choice))
			{
				return false;
			}
			(*Last)->TryGetStringField(TEXT("kind"), Out.Kind);
		}
		FVector At;
		if (VectorField(**Item, TEXT("landing"), At))
		{
			Out.Landing = At;
		}
		return true;
	}
}

bool FSimState::Parse(TConstArrayView<uint8> Line, FSimState& Out, FString& Error)
{
	Out = FSimState();
	TSharedPtr<FJsonObject> Root;
	const FUtf8StringView Text(reinterpret_cast<const UTF8CHAR*>(Line.GetData()), Line.Num());
	if (!FJsonSerializer::Deserialize(TJsonReaderFactory<UTF8CHAR>::CreateFromView(Text), Root) || !Root.IsValid())
	{
		Error = TEXT("模擬器回傳的資料不是 JSON");
		return false;
	}
	if (Root->TryGetStringField(TEXT("error"), Error))
	{
		return false;
	}
	Error = TEXT("模擬器回傳格式錯誤，請重新建置");

	const TSharedPtr<FJsonObject>* Pitch;
	const TSharedPtr<FJsonObject>* Frame;
	const FValues* Score;
	const FValues* Rotation;
	const FValues* Players;
	double Q[4];
	double Goals[2];
	if (!Root->TryGetNumberField(TEXT("tick"), Out.Tick)
		|| !Root->TryGetNumberField(TEXT("seconds"), Out.Seconds)
		|| !Root->TryGetNumberField(TEXT("attack_z"), Out.AttackZ)
		|| !Root->TryGetBoolField(TEXT("done"), Out.bDone)
		|| !Root->TryGetObjectField(TEXT("pitch"), Pitch)
		|| !(*Pitch)->TryGetNumberField(TEXT("n"), Out.TeamSize)
		|| !(*Pitch)->TryGetNumberField(TEXT("x"), Out.HalfWidth)
		|| !(*Pitch)->TryGetNumberField(TEXT("z"), Out.HalfLength)
		|| !Root->TryGetArrayField(TEXT("score"), Score) || !Numbers(*Score, Goals, 2)
		|| !Root->TryGetArrayField(TEXT("ball_rotation"), Rotation) || !Numbers(*Rotation, Q, 4)
		|| !Root->TryGetObjectField(TEXT("frame"), Frame)
		|| !VectorField(**Frame, TEXT("ball"), Out.Ball)
		|| !(*Frame)->TryGetArrayField(TEXT("players"), Players)
		|| Out.TeamSize <= 0 || Players->Num() != Out.TeamSize * 2)
	{
		return false;
	}
	Out.Score[0] = FMath::RoundToInt(Goals[0]);
	Out.Score[1] = FMath::RoundToInt(Goals[1]);
	Out.BallRotation = FQuat(Q[0], Q[1], Q[2], Q[3]).GetNormalized();
	Root->TryGetNumberField(TEXT("selected"), Out.Selected);
	(*Frame)->TryGetNumberField(TEXT("owner"), Out.Owner);

	Out.Players.SetNum(Players->Num());
	for (int32 I = 0; I < Players->Num(); ++I)
	{
		const TSharedPtr<FJsonObject>* Item;
		FSimPlayer& Player = Out.Players[I];
		if (!(*Players)[I]->TryGetObject(Item) || !Points(**Item, Player.Points, 7)
			|| !VectorField(**Item, TEXT("face"), Player.Face))
		{
			return false;
		}
		(*Item)->TryGetNumberField(TEXT("boot"), Player.Boot);
		(*Item)->TryGetStringField(TEXT("phase"), Player.Phase);
	}

	const FValues* Skeletons;
	if ((*Frame)->TryGetArrayField(TEXT("skeletons"), Skeletons))
	{
		for (const TSharedPtr<FJsonValue>& Value : *Skeletons)
		{
			const TSharedPtr<FJsonObject>* Item;
			int32 Index = INDEX_NONE;
			if (!Value->TryGetObject(Item) || !(*Item)->TryGetNumberField(TEXT("player"), Index)
				|| !Out.Players.IsValidIndex(Index))
			{
				return false;
			}
			Out.Players[Index].Joints.SetNum(16);
			if (!Points(**Item, Out.Players[Index].Joints.GetData(), 16))
			{
				return false;
			}
		}
	}

	const FValues* Balance;
	if ((*Frame)->TryGetArrayField(TEXT("balance"), Balance))
	{
		for (int32 I = 0; I < FMath::Min(Balance->Num(), Out.Players.Num()); ++I)
		{
			if (!(*Balance)[I]->TryGetNumber(Out.Players[I].Balance))
			{
				return false;
			}
		}
	}
	const FValues* Drives;
	if ((*Frame)->TryGetArrayField(TEXT("drives"), Drives))
	{
		for (const TSharedPtr<FJsonValue>& Value : *Drives)
		{
			const TSharedPtr<FJsonObject>* Item;
			int32 Index = INDEX_NONE;
			if (!Value->TryGetObject(Item) || !(*Item)->TryGetNumberField(TEXT("player"), Index)
				|| !Out.Players.IsValidIndex(Index)
				|| !(*Item)->TryGetStringField(TEXT("state"), Out.Players[Index].Drive))
			{
				return false;
			}
		}
	}

	const FValues* Events;
	if (Root->TryGetArrayField(TEXT("events"), Events))
	{
		for (const TSharedPtr<FJsonValue>& Value : *Events)
		{
			const TSharedPtr<FJsonObject>* Item;
			FSimEvent& Event = Out.Events.AddDefaulted_GetRef();
			if (!Value->TryGetObject(Item) || !(*Item)->TryGetNumberField(TEXT("tick"), Event.Tick)
				|| !(*Item)->TryGetStringField(TEXT("kind"), Event.Kind))
			{
				return false;
			}
			(*Item)->TryGetNumberField(TEXT("team"), Event.Team);
			(*Item)->TryGetNumberField(TEXT("player"), Event.Player);
			(*Item)->TryGetNumberField(TEXT("points"), Event.Points);
		}
	}

	for (const bool bTouch : {false, true})
	{
		const FValues* Contacts;
		if (!Root->TryGetArrayField(bTouch ? TEXT("touches") : TEXT("contacts"), Contacts))
		{
			continue;
		}
		for (const TSharedPtr<FJsonValue>& Value : *Contacts)
		{
			const TSharedPtr<FJsonObject>* Item;
			FSimContact& Contact = (bTouch ? Out.Touches : Out.Contacts).AddDefaulted_GetRef();
			if (!Value->TryGetObject(Item) || !(*Item)->TryGetNumberField(TEXT("player"), Contact.Player)
				|| !(*Item)->TryGetStringField(TEXT("action"), Contact.Action) && !bTouch)
			{
				return false;
			}
			FString Part;
			(*Item)->TryGetNumberField(TEXT("tick"), Contact.Tick);
			(*Item)->TryGetStringField(TEXT("part"), Part);
			static const TCHAR* const Parts[] = {TEXT("head"), TEXT("chest"), TEXT("hip"), TEXT("left_boot"),
				TEXT("right_boot"), TEXT("left_glove"), TEXT("right_glove")};
			for (int32 I = 0; I < UE_ARRAY_COUNT(Parts); ++I)
			{
				Contact.Part = Part == Parts[I] ? I : Contact.Part;
			}
			FVector Speed;
			Contact.Before = VectorField(**Item, TEXT("before"), Speed) ? Speed.Size() : 0.;
			Contact.After = VectorField(**Item, TEXT("after"), Speed) ? Speed.Size() : 0.;
		}
	}
	const FValues* Pursuits;
	if (Root->TryGetArrayField(TEXT("pursuits"), Pursuits))
	{
		for (const TSharedPtr<FJsonValue>& Value : *Pursuits)
		{
			const TSharedPtr<FJsonObject>* Item;
			const FValues* Runners;
			FSimPursuit& Pursuit = Out.Pursuits.AddDefaulted_GetRef();
			if (!Value->TryGetObject(Item) || !(*Item)->TryGetNumberField(TEXT("tick"), Pursuit.Tick)
				|| !(*Item)->TryGetNumberField(TEXT("reaction_ticks"), Pursuit.Reaction)
				|| !(*Item)->TryGetArrayField(TEXT("runners"), Runners) || Runners->Num() != 2)
			{
				return false;
			}
			for (int32 Team = 0; Team < 2; ++Team)
			{
				const TSharedPtr<FJsonObject>* Runner;
				if ((*Runners)[Team]->TryGetObject(Runner))
				{
					(*Runner)->TryGetNumberField(TEXT("player"), Pursuit.Runners[Team]);
				}
			}
		}
	}
	const FValues* Cues;
	if (Root->TryGetArrayField(TEXT("cues"), Cues))
	{
		for (const TSharedPtr<FJsonValue>& Value : *Cues)
		{
			const TSharedPtr<FJsonObject>* Item;
			FSimCue& Cue = Out.Cues.AddDefaulted_GetRef();
			if (!Value->TryGetObject(Item) || !(*Item)->TryGetStringField(TEXT("act"), Cue.Act)
				|| !(*Item)->TryGetNumberField(TEXT("player"), Cue.Player) || !Out.Players.IsValidIndex(Cue.Player))
			{
				return false;
			}
			(*Item)->TryGetNumberField(TEXT("since"), Cue.Since);
			int32 Due = 0;
			if ((*Item)->TryGetNumberField(TEXT("due"), Due))
			{
				Cue.Due = Due;
			}
		}
	}
	const FValues* Energy;
	if ((*Frame)->TryGetArrayField(TEXT("energy"), Energy))
	{
		Out.Energy.SetNum(Energy->Num());
		if (!Numbers(*Energy, Out.Energy.GetData(), Energy->Num()))
		{
			return false;
		}
	}
	if (!Advice(*Root, TEXT("pair"), Out.Pair) || !Advice(*Root, TEXT("dribble"), Out.Dribble))
	{
		return false;
	}
	Error.Reset();
	return true;
}
