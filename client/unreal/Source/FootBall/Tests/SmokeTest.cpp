#include "Misc/AutomationTest.h"
#include "Modules/ModuleManager.h"

#if WITH_DEV_AUTOMATION_TESTS

// Shows that the editor loads this module and finds its tests.
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FFootBallSmokeTest, "FootBall.Smoke",
	EAutomationTestFlags::EditorContext | EAutomationTestFlags::ClientContext | EAutomationTestFlags::EngineFilter)

bool FFootBallSmokeTest::RunTest(const FString&)
{
	TestTrue(TEXT("module loaded"), FModuleManager::Get().IsModuleLoaded(TEXT("FootBall")));
	return true;
}

#endif
