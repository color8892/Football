#include "Components/InstancedStaticMeshComponent.h"
#include "Components/SkyLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/Texture2D.h"
#include "Engine/TextureCube.h"
#include "Engine/World.h"
#include "HAL/IConsoleManager.h"
#include "Materials/Material.h"
#include "Materials/MaterialInterface.h"
#include "Misc/AutomationTest.h"
#include "Pitch/PitchActor.h"
#include "Pitch/Shapes.h"
#include "Pitch/StadiumActor.h"
#include "Play/LiveCamera.h"
#include "Play/Quality.h"
#include "Sim/Coords.h"
#include "Sim/SimState.h"
#include "Tests/Recordings.h"

#if WITH_DEV_AUTOMATION_TESTS

/** Every level sets the same things, and each of them exists in this engine. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FQualityTest, "FootBall.Pitch.Quality", Recordings::Flags)
bool FQualityTest::RunTest(const FString&)
{
	using namespace FootBallQuality;
	TestTrue(TEXT("medium by default"), Chosen(TEXT("-game")) == ELevel::Medium && Chosen(TEXT("-Quality=best")) == ELevel::Medium);
	TestTrue(TEXT("high"), Chosen(TEXT("-Quality=high")) == ELevel::High);
	TestTrue(TEXT("cinematic"), Chosen(TEXT("-game -Quality=cinematic -Night")) == ELevel::Cinematic);
	for (const ELevel Level : {ELevel::Medium, ELevel::High, ELevel::Cinematic})
	{
		TestEqual(TEXT("settings"), Settings(Level).Num(), Settings(ELevel::Medium).Num());
		for (int32 I = 0; I < Settings(Level).Num(); ++I)
		{
			const TCHAR* Key = Settings(Level)[I].Key;
			TestEqual(TEXT("the same setting"), FString(Key), FString(Settings(ELevel::Medium)[I].Key));
			TestNotNull(Key, IConsoleManager::Get().FindConsoleVariable(Key));
		}
	}
	return true;
}

/** Photographs of lawn, concrete and clouds are there, and the clouds only by day. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FPhotographsTest, "FootBall.Pitch.Photographs", Recordings::Flags)
bool FPhotographsTest::RunTest(const FString&)
{
	for (const TCHAR* Name : {TEXT("GrassColor"), TEXT("GrassNormal"), TEXT("ConcreteColor"), TEXT("ConcreteNormal"), TEXT("ConcreteRough")})
	{
		const UTexture2D* Photo = LoadObject<UTexture2D>(nullptr, *FString::Printf(TEXT("/Game/Look/%s.%s"), Name, Name));
		if (TestNotNull(Name, Photo))
		{
			TestEqual(TEXT("only colours are stored as such"), bool(Photo->SRGB), FString(Name).EndsWith(TEXT("Color")));
		}
	}
	UTextureCube* Clouds = LoadObject<UTextureCube>(nullptr, TEXT("/Game/Look/DaySky.DaySky"));
	TestNotNull(TEXT("the sky"), Clouds);

	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	APitchActor* Pitch = World->SpawnActor<APitchActor>();
	Pitch->Build(34., 52.5);
	const USkyLightComponent* Light = Pitch->FindComponentByClass<USkyLightComponent>();
	const UStaticMeshComponent* Dome = nullptr;
	TInlineComponentArray<UStaticMeshComponent*> Parts(Pitch);
	for (const UStaticMeshComponent* Part : Parts)
	{
		UMaterialInterface* Look = Part->GetMaterial(0);
		if (Look && Look->GetBaseMaterial() == FootBallShapes::Look(TEXT("Sky")))
		{
			Dome = Part;
		}
	}
	if (TestNotNull(TEXT("a dome"), Dome) && TestNotNull(TEXT("light from the sky"), Light))
	{
		for (const bool bNight : {false, true, false})
		{
			Pitch->Light(bNight);
			TestEqual(TEXT("clouds by day"), Dome->IsVisible(), !bNight);
			TestEqual(TEXT("light of the clouds by day"), Light->Cubemap == Clouds, !bNight);
		}
	}
	World->DestroyWorld(false);
	return true;
}

/** What is drawn around the pitch: it is there, out of the way, and only cheers for goals. */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FStadiumTest, "FootBall.Pitch.Stadium", Recordings::Flags)
bool FStadiumTest::RunTest(const FString&)
{
	for (const TCHAR* Name : {TEXT("Grass"), TEXT("Paint"), TEXT("Concrete"), TEXT("Crowd"), TEXT("Board"), TEXT("Kit"), TEXT("Sky")})
	{
		TestNotNull(FString::Printf(TEXT("%s, see tools/make_look.ps1"), Name), FootBallShapes::Look(Name));
	}
	TArray<FSimState> All;
	if (!TestTrue(TEXT("recorded states"), Recordings::States(TEXT("aerial-120"), All)))
	{
		return false;
	}
	const double Wide = All[0].HalfWidth;
	const double Deep = All[0].HalfLength;
	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	AStadiumActor* Stadium = World->SpawnActor<AStadiumActor>();
	Stadium->Build(Wide, Deep);
	AddInfo(FString::Printf(TEXT("%d spectators"), Stadium->Spectators()));
	TestTrue(TEXT("a full house"), Stadium->Spectators() > 10000 && Stadium->Spectators() < 30000);
	int32 Inside = 0;
	FBox Seats(ForceInit);
	TArray<UInstancedStaticMeshComponent*> Crowds;
	Stadium->GetComponents(Crowds);
	for (const UInstancedStaticMeshComponent* Crowd : Crowds)
	{
		for (int32 I = 0; I < Crowd->GetInstanceCount(); ++I)
		{
			FTransform At;
			Crowd->GetInstanceTransform(I, At, true);
			const FVector Spot = FootBallCoords::ToSim(At.GetLocation());
			Inside += FMath::Abs(Spot.X) < Wide + 9. && Spot.Z > -Deep - 7.;
			Seats += Spot;
			// Everybody looks at the pitch.
			if (I % 500 == 0)
			{
				const FVector Look = At.GetRotation().GetForwardVector();
				TestTrue(TEXT("looks at the pitch"), FVector::DotProduct(Look, -At.GetLocation().GetSafeNormal2D()) > 0.2);
			}
		}
	}
	TestEqual(TEXT("spectators on the grass"), Inside, 0);
	TestTrue(TEXT("seats rise above the boards"), Seats.Min.Y > 1. && Seats.Max.Y > 15.);
	// The broadcast camera may be over the track, but never among the people.
	FLiveCamera Camera;
	double Closest = 1000.;
	for (const FSimState& State : All)
	{
		Camera.Update(State, 16. / 9.);
		const FVector Lens = Camera.Location();
		Closest = FMath::Min(Closest, FMath::Min(Wide + 10. - FMath::Abs(Lens.X), Lens.Z + Deep + 8.));
	}
	TestTrue(FString::Printf(TEXT("the camera keeps %.1f m from the stands"), Closest), Closest > 2.);
	World->DestroyWorld(false);
	return true;
}

#endif
