package dev.aureus.client.optimization;

import dev.aureus.client.config.ClientConfig;

/**
 * Perfiles de rendimiento. Deben coincidir con los del launcher
 * ({@code profile_settings} en professional.rs): el launcher escribe estos
 * mismos valores al elegir un perfil y el menú del juego los aplica al
 * recorrerlos.
 */
public enum OptimizationProfile {
    //            nombre             dist sim  fps  part  ent% mezcla mip sombras balanceo
    CUSTOM(       "Personalizado",   12,  8,   144, 25,   50,  0,     0,  false,  false),
    COMPETITIVE(  "Competitivo PvP", 8,   6,   240, 25,   50,  0,     0,  false,  false),
    MEMORY_SAVER( "RAM mínima",      6,   5,   90,  25,   50,  0,     0,  false,  false),
    BATTERY(      "Modo batería",    6,   5,   60,  25,   50,  0,     0,  false,  false),
    MAX_FPS(      "Máximo FPS",      6,   5,   240, 60,   50,  0,     0,  false,  false),
    BALANCED(     "Equilibrado",     10,  8,   144, 220,  75,  2,     2,  false,  true),
    QUALITY(      "Calidad visual",  16,  10,  120, 650,  100, 5,     4,  true,   true);

    private final String label;
    private final int renderDistance;
    private final int simulationDistance;
    private final int targetFps;
    private final int particlesPerTick;
    private final int entityDistancePercent;
    private final int biomeBlendRadius;
    private final int mipmapLevels;
    private final boolean entityShadows;
    private final boolean viewBobbing;

    OptimizationProfile(String label, int renderDistance, int simulationDistance, int targetFps,
                        int particlesPerTick, int entityDistancePercent, int biomeBlendRadius,
                        int mipmapLevels, boolean entityShadows, boolean viewBobbing) {
        this.label = label;
        this.renderDistance = renderDistance;
        this.simulationDistance = simulationDistance;
        this.targetFps = targetFps;
        this.particlesPerTick = particlesPerTick;
        this.entityDistancePercent = entityDistancePercent;
        this.biomeBlendRadius = biomeBlendRadius;
        this.mipmapLevels = mipmapLevels;
        this.entityShadows = entityShadows;
        this.viewBobbing = viewBobbing;
    }

    /** Solo toca rendimiento: el HUD y los perfiles por servidor quedan como estén. */
    public void apply(ClientConfig config) {
        config.profile = name();
        config.limitParticles = true;
        config.adaptiveParticles = this != QUALITY;
        config.maxParticlesPerTick = particlesPerTick;
        config.targetFps = targetFps;
        config.renderDistance = renderDistance;
        config.simulationDistance = simulationDistance;
        config.entityDistancePercent = entityDistancePercent;
        config.biomeBlendRadius = biomeBlendRadius;
        config.mipmapLevels = mipmapLevels;
        config.entityShadows = entityShadows;
        config.viewBobbing = viewBobbing;
    }

    public String label() {
        return label;
    }

    public OptimizationProfile next() {
        OptimizationProfile[] values = values();
        return values[(ordinal() + 1) % values.length];
    }

    /** Nombre para mostrar; un valor desconocido se muestra tal cual. */
    public static String labelOf(String profile) {
        try {
            return valueOf(profile).label;
        } catch (IllegalArgumentException | NullPointerException exception) {
            return String.valueOf(profile);
        }
    }

    public static OptimizationProfile selected(ClientConfig config) {
        try {
            return valueOf(config.profile);
        } catch (IllegalArgumentException | NullPointerException exception) {
            return BALANCED;
        }
    }
}
