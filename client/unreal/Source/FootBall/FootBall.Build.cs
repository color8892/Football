using UnrealBuildTool;

public class FootBall : ModuleRules
{
	public FootBall(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new string[] { "Core", "CoreUObject", "Engine", "InputCore", "EnhancedInput" });
		PrivateDependencyModuleNames.AddRange(new string[] { "ApplicationCore", "Json", "ProceduralMeshComponent", "Slate", "SlateCore" });
		PublicIncludePaths.Add(ModuleDirectory);
	}
}
