using UnrealBuildTool;

public class FootBall : ModuleRules
{
	public FootBall(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new string[] { "Core", "CoreUObject", "Engine", "RenderCore", "RHI", "InputCore", "EnhancedInput" });
		PrivateDependencyModuleNames.AddRange(new string[] { "ApplicationCore", "Json", "MeshDescription", "ProceduralMeshComponent", "Slate", "SlateCore", "StaticMeshDescription" });
		PublicIncludePaths.Add(ModuleDirectory);
	}
}
