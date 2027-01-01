#include "Play/Quality.h"

#include "HAL/IConsoleManager.h"
#include "Misc/Parse.h"

namespace
{
	using FSetting = TPair<const TCHAR*, float>;
	constexpr int32 SettingCount = 10;
	const FSetting Levels[][SettingCount] = {
		{{TEXT("r.DynamicGlobalIlluminationMethod"), 0.f}, {TEXT("r.ReflectionMethod"), 0.f}, {TEXT("r.TSR.History.ScreenPercentage"), 100.f},
			{TEXT("r.Lumen.ScreenProbeGather.DownsampleFactor"), 32.f}, {TEXT("r.Shadow.Virtual.ResolutionLodBiasDirectional"), -0.5f},
			{TEXT("r.ScreenPercentage"), 100.f},
			{TEXT("r.AmbientOcclusionLevels"), 1.f}, {TEXT("r.TSR.History.R11G11B10"), 1.f},
			{TEXT("r.TSR.ShadingRejection.Flickering"), 0.f}, {TEXT("r.TSR.RejectionAntiAliasingQuality"), 1.f}},
		{{TEXT("r.DynamicGlobalIlluminationMethod"), 1.f}, {TEXT("r.ReflectionMethod"), 1.f}, {TEXT("r.TSR.History.ScreenPercentage"), 200.f},
			{TEXT("r.Lumen.ScreenProbeGather.DownsampleFactor"), 16.f}, {TEXT("r.Shadow.Virtual.ResolutionLodBiasDirectional"), -1.5f},
			{TEXT("r.ScreenPercentage"), 100.f},
			{TEXT("r.AmbientOcclusionLevels"), -1.f}, {TEXT("r.TSR.History.R11G11B10"), 1.f},
			{TEXT("r.TSR.ShadingRejection.Flickering"), 1.f}, {TEXT("r.TSR.RejectionAntiAliasingQuality"), 2.f}},
		{{TEXT("r.DynamicGlobalIlluminationMethod"), 1.f}, {TEXT("r.ReflectionMethod"), 1.f}, {TEXT("r.TSR.History.ScreenPercentage"), 200.f},
			{TEXT("r.Lumen.ScreenProbeGather.DownsampleFactor"), 8.f}, {TEXT("r.Shadow.Virtual.ResolutionLodBiasDirectional"), -2.f},
			{TEXT("r.ScreenPercentage"), 150.f},
			{TEXT("r.AmbientOcclusionLevels"), -1.f}, {TEXT("r.TSR.History.R11G11B10"), 0.f},
			{TEXT("r.TSR.ShadingRejection.Flickering"), 1.f}, {TEXT("r.TSR.RejectionAntiAliasingQuality"), 2.f}}};
	const TCHAR* const Names[] = {TEXT("medium"), TEXT("high"), TEXT("cinematic")};
}

FootBallQuality::ELevel FootBallQuality::Chosen(const TCHAR* CommandLine)
{
	FString Value;
	FParse::Value(CommandLine, TEXT("Quality="), Value);
	return Value == Names[1] ? ELevel::High : Value == Names[2] ? ELevel::Cinematic : ELevel::Medium;
}

const TCHAR* FootBallQuality::Name(ELevel Level) { return Names[int32(Level)]; }

TConstArrayView<TPair<const TCHAR*, float>> FootBallQuality::Settings(ELevel Level) { return Levels[int32(Level)]; }

void FootBallQuality::Apply(ELevel Level)
{
	for (const FSetting& Setting : Settings(Level))
	{
		if (IConsoleVariable* Variable = IConsoleManager::Get().FindConsoleVariable(Setting.Key))
		{
			Variable->Set(Setting.Value, ECVF_SetByCode);
		}
	}
}
